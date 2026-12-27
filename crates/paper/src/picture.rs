//! The drawing as pictures, for a preview: exactly what the PDF has, where it has it. No script, no style and no font to
//! fetch, so a site's content policy finds nothing to refuse.

use crate::Drawing;
use crate::font::Face;
use crate::page::Block;
use std::collections::{BTreeMap, BTreeSet};
use std::fmt::{Error, Write};

impl Drawing {
    /// One SVG for each page.
    pub fn pictures(&self) -> Vec<String> {
        let pages = self.pages.iter().enumerate();
        pages
            .map(|(at, page)| {
                let mut svg = String::new();
                self.picture(at + 1, page, &mut svg).expect("a String takes any text");
                svg
            })
            .collect()
    }

    fn picture(&self, number: usize, page: &Block, svg: &mut String) -> Result<(), Error> {
        let ((width, height), pages) = (self.size, self.pages.len());
        write!(
            svg,
            r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 {width} {height}" role="img" aria-label="Page {number} of {pages}"><path fill="#fff" d="M0 0h{width}v{height}H0z"/>"##
        )?;
        for rule in &page.rules {
            let ([r, g, b], [x, y, width, height]) = (rule.color, [rule.x, rule.top, rule.width, rule.height]);
            write!(
                svg,
                r##"<path fill="#{r:02x}{g:02x}{b:02x}" d="M{x} {y:.2}h{width}v{height}h-{width}z"/>"##
            )?;
        }
        // Each letter's shape once, under a name that is the same in every drawing: many may stand in one document, and
        // there the first of a name is taken for all. A space has no shape.
        let runs = page.texts.iter().flat_map(|text| &text.runs).map(|placed| &placed.run);
        let letters = runs.flat_map(|run| run.glyphs.iter().map(|glyph| (run.style.face, glyph.id)));
        let shapes: BTreeMap<_, _> = letters
            .collect::<BTreeSet<_>>()
            .into_iter()
            .map(|(face, id)| ((face, id), face.font().outline(id)))
            .filter(|(_, shape)| !shape.is_empty())
            .collect();
        svg.push_str("<defs>");
        for (letter, shape) in &shapes {
            write!(svg, r#"<path id="{}" d="{shape}"/>"#, name(*letter))?;
        }
        svg.push_str("</defs>");
        for placed in page.texts.iter().flat_map(|text| &text.runs) {
            let style = placed.run.style;
            let (scale, [r, g, b]) = (style.size / style.face.font().units, style.color);
            let (x, y) = (placed.x, placed.top + placed.ascent);
            write!(
                svg,
                r##"<g fill="#{r:02x}{g:02x}{b:02x}" transform="matrix({scale} 0 0 -{scale} {x:.2} {y:.2})">"##
            )?;
            let mut at = 0.0;
            for glyph in &placed.run.glyphs {
                let letter = (style.face, glyph.id);
                if shapes.contains_key(&letter) {
                    let [x, y] = [at + glyph.shift.0, glyph.shift.1].map(|points| (points / scale).round());
                    write!(svg, r##"<use href="#{}" x="{x}""##, name(letter))?;
                    if y != 0.0 {
                        write!(svg, r#" y="{y}""#)?;
                    }
                    svg.push_str("/>");
                }
                at += glyph.advance;
            }
            svg.push_str("</g>");
        }
        svg.push_str("</svg>");
        Ok(())
    }
}

fn name((face, id): (Face, u32)) -> String {
    format!("{face:?}{id}")
}
