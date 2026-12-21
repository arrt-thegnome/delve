//! Studio Theme & Layout tab row emitters and colour/draft helpers.

use delve::layout::{BoardMode, CardDensity, SidePlacement};

use super::draw::{ColourRow, DrawCtx, ROW_GAP};
use super::{StudioHit, COLOUR_ROLES};
use crate::gpu::Gpu;
use crate::looks::{Connectors, Style};
use crate::scene::Scene;
use crate::theme::{Palette, Rgb, Theme};
use crate::themes::{Registry, ShapeFile, Source, ThemeFile};

pub(super) fn format_hex([r, g, b]: Rgb) -> String {
    format!("#{r:02x}{g:02x}{b:02x}")
}

pub(super) fn parse_hex_rgb(raw: &str) -> Option<Rgb> {
    let hex = raw.trim().strip_prefix('#').unwrap_or(raw.trim());
    if hex.len() != 6 || !hex.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    let r = u8::from_str_radix(&hex[0..2], 16).ok()?;
    let g = u8::from_str_radix(&hex[2..4], 16).ok()?;
    let b = u8::from_str_radix(&hex[4..6], 16).ok()?;
    Some([r, g, b])
}

pub(super) fn has_invalid_hex_chars(raw: &str) -> bool {
    let trimmed = raw.trim();
    let body = trimmed.strip_prefix('#').unwrap_or(trimmed);
    body.len() > 6 || body.chars().any(|c| !c.is_ascii_hexdigit())
}

pub(super) fn role_rgb(theme: &Theme, role: &str) -> Rgb {
    theme.roles().into_iter().find(|(k, _)| *k == role).map(|(_, rgb)| rgb).unwrap_or(theme.ink)
}

/// Four curated quick-pick swatches for `role`, sourced purely from built-in
/// theme roles (zero bare RGB literals).
pub(super) fn quick_swatches(reg: &Registry, role: &str) -> Vec<Rgb> {
    let mut out = Vec::with_capacity(4);
    let mut push = |rgb: Rgb| {
        if !out.contains(&rgb) && out.len() < 4 {
            out.push(rgb);
        }
    };
    for name in ["obsidian-dark", "obsidian-light", "silicon-rig-dark", "silicon-rig-light"] {
        if let Some(Ok(t)) = reg.get(name).map(|e| &e.theme) {
            push(role_rgb(t, role));
        }
    }
    if let Some(Ok(t)) = reg.get("obsidian-dark").map(|e| &e.theme) {
        for fallback in [t.hub_edge, t.link, t.label_documented, t.agent, t.hot, t.focus] {
            push(fallback);
        }
    }
    out
}

pub(super) fn draft_theme_for(scene: &Scene) -> ThemeFile {
    let active_name = scene.theme.name;
    let mut file = match scene.themes.get(active_name) {
        Some(e) if matches!(e.source, Source::User(_)) => e.file.clone(),
        Some(e) => ThemeFile {
            name: format!("{}-custom", e.file.name),
            look: e.file.look.clone(),
            based_on: Some(e.file.name.clone()),
            palette: Some(scene.theme.palette),
            ..ThemeFile::default()
        },
        None => {
            let base = match (scene.theme.look, scene.theme.palette) {
                (Style::Default | Style::LivingGarden, Palette::Dark) => "obsidian-dark",
                (Style::Default | Style::LivingGarden, Palette::Light) => "obsidian-light",
                (Style::SiliconRig, Palette::Dark) => "silicon-rig-dark",
                (Style::SiliconRig, Palette::Light) => "silicon-rig-light",
            };
            ThemeFile {
                name: format!("{base}-custom"),
                look: scene.theme.look.word().to_string(),
                based_on: Some(base.to_string()),
                palette: Some(scene.theme.palette),
                ..ThemeFile::default()
            }
        }
    };
    file.shape = ShapeFile {
        connectors: Some(scene.theme.shape.connectors),
        connector_width: Some(scene.theme.shape.connector_width),
        corner_radius: Some(scene.theme.shape.corner_radius),
        dot_grid: Some(scene.theme.shape.dot_grid),
    };
    for role in COLOUR_ROLES {
        file.colours.entry(role.to_string()).or_insert_with(|| role_rgb(&scene.theme, role));
    }
    // The draft holds `selected`, so it holds the selected-text fill too:
    // a file with `selected` alone draws its selected text in it (9.3e).
    file.colours.entry("text_selected".into()).or_insert(scene.theme.text_selected);
    if scene.theme.look == Style::SiliconRig {
        file.effects.entry("screen_bloom".into()).or_insert(scene.theme.rig.fx.screen_bloom);
        file.effects.entry("window_glow".into()).or_insert(scene.theme.rig.fx.window_glow);
    }
    file
}

pub(super) struct ThemeTabArgs<'a> {
    pub chosen: usize,
    pub name: &'a str,
    pub ed_name: bool,
    pub name_err: Option<&'a str>,
    pub failures: &'a [String],
    pub ed_col: Option<&'a str>,
    pub hex_buf: &'a str,
    pub hex_err: Option<&'a str>,
}

impl Scene {
    pub(super) fn draw_theme_tab(&mut self, d: &mut DrawCtx, gpu: &Gpu, mut cy: f32, a: ThemeTabArgs<'_>) -> f32 {
        let presets: Vec<String> = self.themes.drawable().into_iter().map(str::to_string).collect();
        let end = self.draw_chip_row(d, gpu, cy, ("Theme preset", a.chosen == 0), (&presets, self.theme.name), |v| StudioHit::Preset(v.to_string()));
        cy = d.record_row(cy, end);
        let end = self.draw_name_row(d, gpu, cy, (a.chosen == 1, a.ed_name), (a.name, a.name_err));
        cy = d.record_row(cy, end);
        cy = self.draw_contrast_pill(d, gpu, cy, a.failures) + ROW_GAP;

        for (i, role) in COLOUR_ROLES.iter().enumerate() {
            let focused = a.ed_col == Some(*role);
            let row = ColourRow { role, lit: a.chosen == 2 + i, focused, buf: focused.then_some(a.hex_buf), err: if focused { a.hex_err } else { None } };
            let end = self.draw_colour_row(d, gpu, cy, row);
            cy = d.record_row(cy, end);
        }

        let conn_vals = ["curved".into(), "orthogonal".into()];
        let end = self.draw_chip_row(d, gpu, cy, ("Connectors ([shape])", a.chosen == 10), (&conn_vals, self.theme.shape.connectors.word()), |v| {
            StudioHit::Connectors(if v == "curved" { Connectors::Curved } else { Connectors::Orthogonal })
        });
        cy = d.record_row(cy, end);

        let cw = format!("{:.2} px", self.theme.shape.connector_width);
        let end = self.draw_stepper_row(d, gpu, cy, ("Connector width", &cw, a.chosen == 11), (StudioHit::ConnectorWidth(-1), StudioHit::ConnectorWidth(1)));
        cy = d.record_row(cy, end);

        let cr = format!("{:.0} px", self.theme.shape.corner_radius);
        let end = self.draw_stepper_row(d, gpu, cy, ("Corner radius", &cr, a.chosen == 12), (StudioHit::CornerRadius(-1), StudioHit::CornerRadius(1)));
        cy = d.record_row(cy, end);

        let on_off = ["off".into(), "on".into()];
        let end = self.draw_chip_row(d, gpu, cy, ("Dot grid", a.chosen == 13), (&on_off, if self.theme.shape.dot_grid { "on" } else { "off" }), |v| StudioHit::DotGrid(v == "on"));
        cy = d.record_row(cy, end);

        if self.theme.look == Style::SiliconRig {
            let sb = format!("{:.1}", self.theme.rig.fx.screen_bloom);
            let end = self.draw_stepper_row(d, gpu, cy, ("Screen bloom", &sb, a.chosen == 14), (StudioHit::Effect("screen_bloom", -1), StudioHit::Effect("screen_bloom", 1)));
            cy = d.record_row(cy, end);
            let wg = format!("{:.1}", self.theme.rig.fx.window_glow);
            let end = self.draw_stepper_row(d, gpu, cy, ("Window glow", &wg, a.chosen == 15), (StudioHit::Effect("window_glow", -1), StudioHit::Effect("window_glow", 1)));
            cy = d.record_row(cy, end);
        }
        cy
    }

    pub(super) fn draw_layout_tab(&mut self, d: &mut DrawCtx, gpu: &Gpu, mut cy: f32, chosen: usize) -> f32 {
        let on_off = ["off".into(), "on".into()];
        let places = ["right", "left", "window", "hidden"].map(str::to_string);
        let end = self.draw_chip_row(d, gpu, cy, ("Side placement", chosen == 0), (&places, self.layout_cfg.side_placement.as_str()), |v| {
            StudioHit::SidePlacement(SidePlacement::parse(v).unwrap_or(SidePlacement::Right))
        });
        cy = d.record_row(cy, end);

        let sw = format!("{} px", self.layout_cfg.side_pane_width);
        let end = self.draw_stepper_row(d, gpu, cy, ("Side pane width", &sw, chosen == 1), (StudioHit::SideWidth(-1), StudioHit::SideWidth(1)));
        cy = d.record_row(cy, end);

        let end = self.draw_chip_row(d, gpu, cy, ("Show key bar", chosen == 2), (&on_off, if self.layout_cfg.show_key_bar { "on" } else { "off" }), |v| StudioHit::ShowKeyBar(v == "on"));
        cy = d.record_row(cy, end);

        let end = self.draw_chip_row(d, gpu, cy, ("Show top bar", chosen == 3), (&on_off, if self.layout_cfg.show_top_bar { "on" } else { "off" }), |v| StudioHit::ShowTopBar(v == "on"));
        cy = d.record_row(cy, end);

        let bmodes = ["docked", "folded", "hidden"].map(str::to_string);
        let end = self.draw_chip_row(d, gpu, cy, ("What's running", chosen == 4), (&bmodes, self.layout_cfg.board_mode.as_str()), |v| {
            StudioHit::BoardMode(BoardMode::parse(v).unwrap_or(BoardMode::Docked))
        });
        cy = d.record_row(cy, end);

        let dens = ["compact", "normal", "roomy"].map(str::to_string);
        let end = self.draw_chip_row(d, gpu, cy, ("Card density", chosen == 5), (&dens, self.layout_cfg.card_density.as_str()), |v| {
            StudioHit::CardDensity(CardDensity::parse(v).unwrap_or(CardDensity::Normal))
        });
        cy = d.record_row(cy, end);

        let bf = format!("{}", self.layout_cfg.bus_fold_threshold);
        let end = self.draw_stepper_row(d, gpu, cy, ("Bus fold threshold", &bf, chosen == 6), (StudioHit::BusFold(-1), StudioHit::BusFold(1)));
        cy = d.record_row(cy, end);

        let ui = format!("{}%", self.settings.ui_size);
        let end = self.draw_stepper_row(d, gpu, cy, ("UI size", &ui, chosen == 7), (StudioHit::UiSize(-1), StudioHit::UiSize(1)));
        cy = d.record_row(cy, end);

        let rd = format!("{}%", self.settings.reading_size);
        let end = self.draw_stepper_row(d, gpu, cy, ("Reading size", &rd, chosen == 8), (StudioHit::ReadingSize(-1), StudioHit::ReadingSize(1)));
        cy = d.record_row(cy, end);

        let rm_vals = ["follow", "on", "off"].map(str::to_string);
        let rm_cur = match self.layout_cfg.reduced_motion { None => "follow", Some(true) => "on", Some(false) => "off" };
        let end = self.draw_chip_row(d, gpu, cy, ("Reduced motion", chosen == 9), (&rm_vals, rm_cur), |v| {
            StudioHit::ReducedMotion(match v { "on" => Some(true), "off" => Some(false), _ => None })
        });
        d.record_row(cy, end)
    }
}
