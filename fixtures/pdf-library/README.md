# Library

A made-up library for Delve's `pdf-` shots (`bin/shots`): a work page whose `file:` line names a 24-page made-up book in `files/`, read in the PDF reader, and its parent question. `files/harbour-book.pdf` is written by Delve's fixture generator (`delve::pdf::fixture::write_book`), and a test checks it still matches; `files/damaged.pdf` is the same book cut in half, so it won't open. `highlights/harbour-book.pdf.md` holds the book's highlights for the `pdf-highlight` shots: three on page 11 (labelled 7: a sentence over two lines, one overlapping it, one word) and one saved for page 12 whose words are on page 13, so it is not found; `highlights/damaged.pdf.md` gives the damaged file two highlights, so the Files pane keeps it though no page names it. Not research: the book's text is made up.

## Truth rules

Labels say how well a claim is sourced: DOCUMENTED, DISPUTED or FALSE. An agent's label waits for a person to confirm it.
