//! Minimal OpenAPI 3.1 JSON schema for `GET /api/v1/openapi.json`.

use serde_json::{json, Map, Value};

/// Every `/api/v1/` route `(METHOD, PATH)` exposed by `delve serve`.
/// Tested to stay in sync with [`document`].
pub const V1_ROUTES: &[(&str, &str)] = &[
    ("GET", "/api/v1/libraries"),
    ("GET", "/api/v1/find"),
    ("GET", "/api/v1/pages/{id}"),
    ("POST", "/api/v1/pages/status"),
    ("POST", "/api/v1/pages"),
    ("POST", "/api/v1/pages/{id}/link"),
    ("POST", "/api/v1/pages/{id}/kind"),
    ("POST", "/api/v1/pages/{id}/note"),
    ("POST", "/api/v1/pages/{id}/work-link"),
    ("POST", "/api/v1/pages/{id}/keep"),
    ("POST", "/api/v1/pages/{id}/put-back"),
    ("POST", "/api/v1/pages/{id}/confirm-label"),
    ("POST", "/api/v1/capture"),
    ("POST", "/api/v1/undo"),
    ("GET", "/api/v1/review"),
    ("GET", "/api/v1/health"),
    ("GET", "/api/v1/lineage/{id}"),
    ("GET", "/api/v1/timeline/{id}"),
    ("GET", "/api/v1/meanwhile/{id}"),
    ("GET", "/api/v1/runs"),
    ("GET", "/api/v1/runs/{id}/debrief"),
    ("GET", "/api/v1/events"),
    ("GET", "/api/v1/plugins"),
    ("GET", "/api/v1/models"),
    ("GET", "/api/v1/schema"),
    ("POST", "/api/v1/agents/expand"),
    ("POST", "/api/v1/agents/ask"),
    ("POST", "/api/v1/agents/garden"),
    ("POST", "/api/v1/chat"),
    ("GET", "/api/v1/openapi.json"),
];

fn lib_param() -> Value {
    json!({ "$ref": "#/components/parameters/LibrarySlug" })
}

fn id_param(desc: &str) -> Value {
    json!({
        "name": "id",
        "in": "path",
        "required": true,
        "description": desc,
        "schema": { "type": "string" }
    })
}

fn json_body(schema: Value) -> Value {
    json!({
        "required": true,
        "content": { "application/json": { "schema": schema } }
    })
}

fn json_ok(desc: &str, schema: Value) -> Value {
    json!({
        "200": {
            "description": desc,
            "content": { "application/json": { "schema": schema } }
        },
        "400": { "description": "Invalid request or library slug", "content": { "application/json": { "schema": { "$ref": "#/components/schemas/Refusal" } } } },
        "403": { "description": "Not paired or forbidden by guardrail", "content": { "application/json": { "schema": { "$ref": "#/components/schemas/Refusal" } } } },
        "404": { "description": "Page, run, or library not found", "content": { "application/json": { "schema": { "$ref": "#/components/schemas/Refusal" } } } }
    })
}

fn mutation_responses(desc: &str) -> Value {
    let mut r = json_ok(desc, json!({ "$ref": "#/components/schemas/MutationOutcome" }));
    r["422"] = json!({
        "description": "Refused by library truth/review rules",
        "content": { "application/json": { "schema": { "$ref": "#/components/schemas/Refusal" } } }
    });
    r
}

/// Builds the OpenAPI 3.1.0 document describing every `/api/v1/` endpoint.
pub fn document() -> Value {
    let mut paths = Map::new();

    paths.insert(
        "/api/v1/libraries".into(),
        json!({
            "get": {
                "summary": "List configured library slugs and default library status",
                "responses": json_ok("Configured libraries", json!({
                    "type": "object",
                    "properties": {
                        "default_loaded": { "type": "boolean" },
                        "default": { "type": "object", "properties": { "loaded": { "type": "boolean" }, "page_count": { "type": "integer" } } },
                        "libraries": { "type": "array", "items": { "type": "object", "properties": { "slug": { "type": "string" }, "loaded": { "type": "boolean" } } } }
                    }
                }))
            }
        }),
    );

    paths.insert(
        "/api/v1/find".into(),
        json!({
            "get": {
                "summary": "Find pages matching a query",
                "parameters": [
                    lib_param(),
                    { "name": "q", "in": "query", "schema": { "type": "string" } },
                    { "name": "limit", "in": "query", "schema": { "type": "integer", "minimum": 1, "maximum": 200 } }
                ],
                "responses": json_ok("Matching pages in rank order", json!({
                    "type": "object",
                    "properties": { "results": { "type": "array", "items": { "type": "object" } } }
                }))
            }
        }),
    );

    paths.insert(
        "/api/v1/pages".into(),
        json!({
            "post": {
                "summary": "Create a new page under a parent (add_under)",
                "parameters": [lib_param()],
                "requestBody": json_body(json!({
                    "type": "object",
                    "required": ["title"],
                    "properties": {
                        "parent": { "type": "string", "description": "Parent page ID (defaults to the library's Home page)" },
                        "title": { "type": "string" }
                    }
                })),
                "responses": mutation_responses("Page created")
            }
        }),
    );

    paths.insert(
        "/api/v1/pages/status".into(),
        json!({
            "post": {
                "summary": "Batch page status and review waiting lookup in exact input order",
                "parameters": [lib_param()],
                "requestBody": json_body(json!({
                    "type": "object",
                    "required": ["ids"],
                    "properties": { "ids": { "type": "array", "items": { "type": "string" } } }
                })),
                "responses": json_ok("Batch PageStatus list", json!({
                    "type": "object",
                    "properties": { "pages": { "type": "array", "items": { "$ref": "#/components/schemas/PageStatus" } } }
                }))
            }
        }),
    );

    paths.insert(
        "/api/v1/pages/{id}".into(),
        json!({
            "get": {
                "summary": "Read an enriched page view",
                "parameters": [id_param("Page ID"), lib_param()],
                "responses": json_ok("Enriched PageView", json!({ "type": "object" }))
            }
        }),
    );

    paths.insert(
        "/api/v1/pages/{id}/link".into(),
        json!({
            "post": {
                "summary": "Link an existing page under a parent (link_under)",
                "parameters": [id_param("Child page ID"), lib_param()],
                "requestBody": json_body(json!({
                    "type": "object",
                    "required": ["parent"],
                    "properties": { "parent": { "type": "string" } }
                })),
                "responses": mutation_responses("Page linked")
            }
        }),
    );

    paths.insert(
        "/api/v1/pages/{id}/kind".into(),
        json!({
            "post": {
                "summary": "Set a page's kind (claim, question, hunch, position, work, group, person, none)",
                "parameters": [id_param("Page ID"), lib_param()],
                "requestBody": json_body(json!({
                    "type": "object",
                    "required": ["kind"],
                    "properties": { "kind": { "type": "string" } }
                })),
                "responses": mutation_responses("Kind updated")
            }
        }),
    );

    paths.insert(
        "/api/v1/pages/{id}/note".into(),
        json!({
            "post": {
                "summary": "Replace a page's Markdown body text",
                "parameters": [id_param("Page ID"), lib_param()],
                "requestBody": json_body(json!({
                    "type": "object",
                    "required": ["text"],
                    "properties": { "text": { "type": "string" } }
                })),
                "responses": mutation_responses("Note updated")
            }
        }),
    );

    paths.insert(
        "/api/v1/pages/{id}/work-link".into(),
        json!({
            "post": {
                "summary": "Set a work page's link URL",
                "parameters": [id_param("Work page ID"), lib_param()],
                "requestBody": json_body(json!({
                    "type": "object",
                    "required": ["url"],
                    "properties": { "url": { "type": "string" } }
                })),
                "responses": mutation_responses("Work link updated")
            }
        }),
    );

    paths.insert(
        "/api/v1/pages/{id}/keep".into(),
        json!({
            "post": {
                "summary": "Accept an agent-created page and confirm its labels",
                "parameters": [id_param("Page ID"), lib_param()],
                "responses": mutation_responses("Page accepted")
            }
        }),
    );

    paths.insert(
        "/api/v1/pages/{id}/put-back".into(),
        json!({
            "post": {
                "summary": "Revert or archive the latest agent change on a page",
                "parameters": [id_param("Page ID"), lib_param()],
                "responses": mutation_responses("Page put back")
            }
        }),
    );

    paths.insert(
        "/api/v1/pages/{id}/confirm-label".into(),
        json!({
            "post": {
                "summary": "Confirm an agent's label on a page or a link (when 'other' is provided)",
                "parameters": [id_param("Page ID"), lib_param()],
                "requestBody": json_body(json!({
                    "type": "object",
                    "properties": { "other": { "type": "string", "description": "Other page ID for a link label" } }
                })),
                "responses": mutation_responses("Label confirmed")
            }
        }),
    );

    paths.insert(
        "/api/v1/capture".into(),
        json!({
            "post": {
                "summary": "Capture a thought, question, or URL into a parent or Phone inbox",
                "parameters": [lib_param()],
                "requestBody": json_body(json!({
                    "type": "object",
                    "required": ["text"],
                    "properties": {
                        "text": { "type": "string" },
                        "parent": { "type": "string" },
                        "question": { "type": "boolean" },
                        "choice": { "type": "string", "enum": ["ask", "link", "new"] },
                        "existing": { "type": "string" }
                    }
                })),
                "responses": mutation_responses("Captured or duplicate offered")
            }
        }),
    );

    paths.insert(
        "/api/v1/undo".into(),
        json!({
            "post": {
                "summary": "Undo the most recent mutation in the active library session",
                "parameters": [lib_param()],
                "responses": mutation_responses("Last mutation undone")
            }
        }),
    );

    paths.insert(
        "/api/v1/review".into(),
        json!({
            "get": {
                "summary": "List review queue rows and counts",
                "parameters": [lib_param()],
                "responses": json_ok("Review rows and counts", json!({ "type": "object" }))
            }
        }),
    );

    paths.insert(
        "/api/v1/health".into(),
        json!({
            "get": {
                "summary": "Compute library health metrics",
                "parameters": [lib_param()],
                "responses": json_ok("Health report", json!({ "type": "object" }))
            }
        }),
    );

    paths.insert(
        "/api/v1/lineage/{id}".into(),
        json!({
            "get": {
                "summary": "Build influence lineage for a page",
                "parameters": [id_param("Page ID"), lib_param()],
                "responses": json_ok("Lineage view", json!({ "type": "object" }))
            }
        }),
    );

    paths.insert(
        "/api/v1/timeline/{id}".into(),
        json!({
            "get": {
                "summary": "Build chronological timeline for a question",
                "parameters": [id_param("Question page ID"), lib_param()],
                "responses": json_ok("Timeline view", json!({ "type": "object" }))
            }
        }),
    );

    paths.insert(
        "/api/v1/meanwhile/{id}".into(),
        json!({
            "get": {
                "summary": "Build Meanwhile strip for a question timeline",
                "parameters": [id_param("Question page ID"), lib_param()],
                "responses": json_ok("Meanwhile view", json!({ "type": "object" }))
            }
        }),
    );

    paths.insert(
        "/api/v1/runs".into(),
        json!({
            "get": {
                "summary": "List known agent run cards",
                "parameters": [lib_param()],
                "responses": json_ok("Agent runs", json!({
                    "type": "object",
                    "properties": { "runs": { "type": "array", "items": { "type": "object" } } }
                }))
            }
        }),
    );

    paths.insert(
        "/api/v1/runs/{id}/debrief".into(),
        json!({
            "get": {
                "summary": "Read structured debrief for an agent run",
                "parameters": [id_param("Run ID"), lib_param()],
                "responses": json_ok("Run debrief", json!({ "type": "object" }))
            }
        }),
    );

    paths.insert(
        "/api/v1/events".into(),
        json!({
            "get": {
                "summary": "Live Server-Sent Events stream (label.confirmed, page.updated, run.finished, sync.status)",
                "parameters": [lib_param()],
                "responses": {
                    "200": { "description": "SSE event stream", "content": { "text/event-stream": { "schema": { "type": "string" } } } },
                    "503": { "description": "Too many concurrent SSE subscribers", "content": { "application/json": { "schema": { "$ref": "#/components/schemas/Refusal" } } } }
                }
            }
        }),
    );

    paths.insert(
        "/api/v1/agents/expand".into(),
        json!({
            "post": {
                "summary": "Preview (dry_run) or start an Expand agent run (--local only; live requires --allow-agents and confirm: true)",
                "parameters": [lib_param()],
                "requestBody": json_body(json!({
                    "type": "object",
                    "required": ["id"],
                    "properties": {
                        "id": { "type": "string" },
                        "model": { "type": "string" },
                        "dry_run": { "type": "boolean" },
                        "confirm": { "type": "boolean" }
                    }
                })),
                "responses": mutation_responses("Dry-run preview or started run ID")
            }
        }),
    );

    paths.insert(
        "/api/v1/agents/ask".into(),
        json!({
            "post": {
                "summary": "Preview (dry_run) or start an Ask agent run (--local only; live requires --allow-agents and confirm: true)",
                "parameters": [lib_param()],
                "requestBody": json_body(json!({
                    "type": "object",
                    "required": ["id", "question"],
                    "properties": {
                        "id": { "type": "string" },
                        "question": { "type": "string" },
                        "model": { "type": "string" },
                        "dry_run": { "type": "boolean" },
                        "confirm": { "type": "boolean" }
                    }
                })),
                "responses": mutation_responses("Dry-run preview or started run ID")
            }
        }),
    );

    paths.insert(
        "/api/v1/agents/garden".into(),
        json!({
            "post": {
                "summary": "Preview (dry_run) or start a Gardener agent run (--local only; live requires --allow-agents and confirm: true)",
                "parameters": [lib_param()],
                "requestBody": json_body(json!({
                    "type": "object",
                    "properties": {
                        "model": { "type": "string" },
                        "dry_run": { "type": "boolean" },
                        "confirm": { "type": "boolean" }
                    }
                })),
                "responses": mutation_responses("Dry-run preview or started run ID")
            }
        }),
    );

    paths.insert(
        "/api/v1/chat".into(),
        json!({
            "post": {
                "summary": "Preview (dry_run JSON) or stream Navigator chat over SSE (--local only; live requires --allow-agents)",
                "parameters": [lib_param()],
                "requestBody": json_body(json!({
                    "type": "object",
                    "required": ["at", "message"],
                    "properties": {
                        "at": { "type": "string" },
                        "message": { "type": "string" },
                        "select": { "type": "string" },
                        "model": { "type": "string" },
                        "dry_run": { "type": "boolean" }
                    }
                })),
                "responses": {
                    "200": {
                        "description": "Dry-run preview JSON or text/event-stream (step, text, done, reply, error)",
                        "content": {
                            "application/json": { "schema": { "type": "object" } },
                            "text/event-stream": { "schema": { "type": "string" } }
                        }
                    },
                    "403": { "description": "Blocked in paired mode, without --allow-agents, or under DELVE_LOCAL" }
                }
            }
        }),
    );

    paths.insert(
        "/api/v1/plugins".into(),
        json!({
            "get": {
                "summary": "List discovered user plugins and validation errors (read-only metadata)",
                "responses": json_ok("Plugin discovery report", json!({
                    "type": "object",
                    "properties": {
                        "plugins_dir": { "type": "string" },
                        "plugins": { "type": "array", "items": { "type": "object" } },
                        "errors": { "type": "array", "items": { "type": "object" } }
                    }
                }))
            }
        }),
    );

    paths.insert(
        "/api/v1/models".into(),
        json!({
            "get": {
                "summary": "List built-in and configured/plugin model backends (metadata only, never secret values)",
                "responses": json_ok("Model backend registry report", json!({
                    "type": "object",
                    "properties": {
                        "local_mode": { "type": "boolean" },
                        "models": { "type": "array", "items": { "type": "object" } },
                        "errors": { "type": "array", "items": { "type": "string" } }
                    }
                }))
            }
        }),
    );

    paths.insert(
        "/api/v1/schema".into(),
        json!({
            "get": {
                "summary": "Read the active library's resolved schema.toml and validation problems",
                "parameters": [lib_param()],
                "responses": json_ok("Library schema metadata and problems", json!({
                    "type": "object",
                    "properties": {
                        "has_schema": { "type": "boolean" },
                        "schema": { "type": ["object", "null"] },
                        "problems": { "type": "array", "items": { "type": "string" } }
                    }
                }))
            }
        }),
    );

    paths.insert(
        "/api/v1/openapi.json".into(),
        json!({
            "get": {
                "summary": "OpenAPI 3.1 schema for the Delve /api/v1/ HTTP API",
                "responses": json_ok("OpenAPI 3.1 JSON document", json!({ "type": "object" }))
            }
        }),
    );

    json!({
        "openapi": "3.1.0",
        "info": {
            "title": "Delve HTTP API",
            "version": env!("CARGO_PKG_VERSION"),
            "description": "Versioned HTTP+JSON and SSE API over delve::Session for local companions, web UIs, and paired phone access."
        },
        "components": {
            "parameters": {
                "LibrarySlug": {
                    "name": "library",
                    "in": "query",
                    "required": false,
                    "description": "Optional [libraries] slug from config.toml ([a-z0-9_-]+). Defaults to the primary library.",
                    "schema": { "type": "string", "pattern": "^[a-z0-9_-]+$" }
                }
            },
            "schemas": {
                "Refusal": {
                    "type": "object",
                    "properties": { "refused": { "type": "string" } }
                },
                "MutationOutcome": {
                    "type": "object",
                    "properties": {
                        "what": { "type": "string" },
                        "id": { "type": ["string", "null"] },
                        "paths": { "type": "array", "items": { "type": "string" } },
                        "events": { "type": "array", "items": { "type": "object" } }
                    }
                },
                "PageStatus": {
                    "type": "object",
                    "properties": {
                        "id": { "type": "string" },
                        "found": { "type": "boolean" },
                        "title": { "type": "string" },
                        "kind": { "type": "string" },
                        "label": { "type": ["string", "null"] },
                        "label_raw": { "type": "string" },
                        "label_by_agent": { "type": "boolean" },
                        "proposed": { "type": "boolean" },
                        "waiting": { "type": "boolean" },
                        "provenance": { "type": ["object", "null"] },
                        "label_provenance": { "type": ["object", "null"] }
                    }
                }
            }
        },
        "paths": paths
    })
}
