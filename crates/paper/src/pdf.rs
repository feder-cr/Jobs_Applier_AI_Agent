//! The drawing as a file. Its text is in the order it is read, twice: as it is drawn, and as tags for a screen reader
//! (PDF/UA-1).

use crate::Drawing;
use crate::page::{Block, Placed, Role, Text};
use chrono::{Datelike, NaiveDate};
use krilla::action::{Action, LinkAction};
use krilla::annotation::{Annotation, LinkAnnotation, Target};
use krilla::color::rgb;
use krilla::configure::{Accessibility, ConfigurationBuilder};
use krilla::destination::XyzDestination;
use krilla::geom::{PathBuilder, Point, Rect};
use krilla::metadata::{DateTime, Metadata};
use krilla::outline::{Outline, OutlineNode};
use krilla::page::{Page, PageSettings};
use krilla::paint::Fill;
use krilla::surface::Surface;
use krilla::tagging::{
    Artifact, ArtifactType, ContentTag, Identifier, ListNumbering, Node, SpanTag, Tag, TagGroup, TagTree,
};
use krilla::text::{GlyphId, KrillaGlyph};
use krilla::{Document, SerializeSettings};
use std::num::NonZeroU16;

impl Drawing {
    /// The file, with the day it is made. The same drawing on the same day is the same file, byte for byte.
    pub fn pdf(&self, day: NaiveDate) -> Vec<u8> {
        let configuration = ConfigurationBuilder::new()
            .with_accessibility_validator(Accessibility::UA1)
            .finish()
            .expect("one standard cannot contradict another");
        let mut document = Document::new_with(SerializeSettings {
            configuration,
            ..SerializeSettings::default()
        });
        document.set_metadata(self.metadata(day));
        let mut tags = Tags {
            tree: TagTree::new().with_lang(Some(self.language.as_str().into())),
            headings: Outline::new(),
            list: None,
            mark: None,
        };
        for (number, block) in self.pages.iter().enumerate() {
            let size = PageSettings::from_wh(self.size.0, self.size.1).expect("paper has a size");
            let mut page = document.start_page_with(size);
            // One surface for the whole page: each new one counts its pieces from zero again, and tags need every
            // number once.
            let mut drawn = draw(block, &mut page.surface()).into_iter();
            for text in &block.texts {
                let inside = text
                    .runs
                    .iter()
                    .zip(&mut drawn)
                    .map(|(run, letters)| linked(run, letters, &mut page));
                tags.add(text, inside.collect(), number);
            }
            page.finish();
        }
        tags.end_list();
        document.set_tag_tree(tags.tree);
        document.set_outline(tags.headings);
        document
            .finish()
            .expect("the fonts are whole, and letters they do not have were refused")
    }

    fn metadata(&self, day: NaiveDate) -> Metadata {
        // Years before Christ and after 9999 are nobody's today.
        let part = |number: u32| u8::try_from(number).unwrap_or(1);
        let date = DateTime::new(u16::try_from(day.year()).unwrap_or_default())
            .month(part(day.month()))
            .day(part(day.day()))
            .hour(0)
            .minute(0)
            .second(0)
            .utc_offset_hour(0)
            .utc_offset_minute(0);
        Metadata::new()
            .title(self.title.clone())
            .authors(vec![self.author.clone()])
            .creator("AIHawk".into())
            .language(self.language.as_str().into())
            .creation_date(date)
    }
}

fn fill([r, g, b]: [u8; 3]) -> Option<Fill> {
    Some(Fill {
        paint: rgb::Color::new(r, g, b).into(),
        ..Fill::default()
    })
}

/// Draws a page and says which number each of its runs has.
fn draw(page: &Block, surface: &mut Surface) -> Vec<Identifier> {
    for rule in &page.rules {
        let mut path = PathBuilder::new();
        path.push_rect(Rect::from_xywh(rule.x, rule.top, rule.width, rule.height).expect("a line has a size"));
        surface.start_tagged(ContentTag::Artifact(Artifact::with_kind(ArtifactType::Other)));
        surface.set_fill(fill(rule.color));
        surface.draw_path(&path.finish().expect("it holds a line"));
        surface.end_tagged();
    }
    let runs = page.texts.iter().flat_map(|text| &text.runs);
    runs.map(|placed| {
        let (run, style) = (&placed.run, placed.run.style);
        let glyphs: Vec<_> = run
            .glyphs
            .iter()
            .map(|glyph| {
                let [advance, x, y] = [glyph.advance, glyph.shift.0, glyph.shift.1].map(|points| points / style.size);
                KrillaGlyph::new(GlyphId::new(glyph.id), advance, x, y, 0.0, glyph.letters.clone(), None)
            })
            .collect();
        let from = Point::from_xy(placed.x, placed.top + placed.ascent);
        let number = surface.start_tagged(ContentTag::Span(SpanTag::empty()));
        surface.set_fill(fill(style.color));
        surface.draw_glyphs(
            from,
            &glyphs,
            style.face.font().embedded.clone(),
            &run.text,
            style.size,
            false,
        );
        surface.end_tagged();
        number
    })
    .collect()
}

/// Letters, and the link around them where they lead somewhere.
fn linked(placed: &Placed, letters: Identifier, page: &mut Page) -> Node {
    let place = Rect::from_xywh(placed.x, placed.top, placed.run.width(), placed.height);
    let (Some(to), Some(place)) = (&placed.run.link, place) else {
        return letters.into();
    };
    let target = Target::Action(Action::Link(LinkAction::new(ascii(to))));
    let words = placed.run.text.trim().to_owned();
    let link = Annotation::new_link(LinkAnnotation::new(place, target), Some(words));
    let link = page.add_tagged_annotation(link);
    TagGroup::with_children(Tag::Link, vec![letters.into(), link.into()]).into()
}

/// An address as a PDF takes it: other letters as the bytes they are sent as.
fn ascii(address: &str) -> String {
    let written = |byte: u8| {
        if byte.is_ascii() {
            char::from(byte).into()
        } else {
            format!("%{byte:02X}")
        }
    };
    address.bytes().map(written).collect()
}

/// What each text is, as a screen reader needs it.
struct Tags {
    tree: TagTree,
    /// The standard asks for them as a list too, which a viewer can show beside the page.
    headings: Outline,
    list: Option<TagGroup>,
    mark: Option<TagGroup>,
}

impl Tags {
    fn add(&mut self, text: &Text, inside: Vec<Node>, page: usize) {
        let words = || {
            text.runs
                .iter()
                .map(|placed| placed.run.text.as_str())
                .collect::<String>()
        };
        let heading = |level, words| Tag::Hn(NonZeroU16::MIN.saturating_add(level), Some(words));
        match text.role {
            Role::Name => self.push(TagGroup::with_children(heading(0, words()), inside)),
            Role::Heading => {
                if let Some(first) = text.runs.first() {
                    let place = XyzDestination::new(page, Point::from_xy(first.x, first.top));
                    self.headings.push_child(OutlineNode::new(words(), place));
                }
                self.push(TagGroup::with_children(heading(1, words()), inside));
            }
            Role::Text => self.push(TagGroup::with_children(Tag::P, inside)),
            Role::Mark => self.mark = Some(TagGroup::with_children(Tag::Lbl, inside)),
            Role::Point => {
                // A point that goes on over the page has no second mark.
                let words = TagGroup::with_children(Tag::LBody, inside);
                let point = self.mark.take().into_iter().chain([words]).map(Node::from).collect();
                self.list
                    .get_or_insert_with(|| TagGroup::new(Tag::L(ListNumbering::Disc)))
                    .push(TagGroup::with_children(Tag::LI, point));
            }
        }
    }

    fn push(&mut self, group: TagGroup) {
        self.end_list();
        self.tree.push(group);
    }

    fn end_list(&mut self) {
        if let Some(list) = self.list.take() {
            self.tree.push(list);
        }
    }
}
