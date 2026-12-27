//! Pieces of a resume, each with a height, and how they are shared out among pages.

use crate::lines::{Run, Span, Style, lines};

/// What a text is, for programs that read it aloud.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Role {
    Name,
    Heading,
    Text,
    /// The mark of a point, and the point.
    Mark,
    Point,
}

/// Letters where they stand, in points from the upper left corner.
#[derive(Debug)]
pub struct Placed {
    pub x: f32,
    pub top: f32,
    pub height: f32,
    /// From the top to the letters' foot.
    pub ascent: f32,
    pub run: Run,
}

#[derive(Debug)]
pub struct Text {
    pub role: Role,
    pub runs: Vec<Placed>,
}

#[derive(Debug)]
pub struct Rule {
    pub x: f32,
    pub top: f32,
    pub width: f32,
    pub height: f32,
    pub color: [u8; 3],
}

/// Where a text stands beside others.
#[derive(Debug, Clone, Copy)]
pub struct Column {
    pub x: f32,
    pub width: f32,
    pub centered: bool,
}

/// What stays on one page. Its texts are in the order they are read, wherever they stand.
#[derive(Debug, Default)]
pub struct Block {
    pub height: f32,
    pub texts: Vec<Text>,
    pub rules: Vec<Rule>,
    /// It may go on over the next page all the same.
    pub flows: bool,
    /// Where: above a text, and where two of its lines at least stay on each page.
    cuts: Vec<f32>,
    /// How much of what follows has to stand on the same page.
    pub ahead: f32,
}

impl Block {
    pub fn space(height: f32) -> Self {
        Self {
            height,
            ..Self::default()
        }
    }

    pub fn rule(width: f32, height: f32, color: [u8; 3]) -> Self {
        let mut block = Self::space(height);
        let (x, top) = (0.0, 0.0);
        block.rules.push(Rule {
            x,
            top,
            width,
            height,
            color,
        });
        block
    }

    /// Sets a paragraph from this height on. One without words is an empty line.
    pub fn text(&mut self, role: Role, spans: &[Span], style: Style, column: Column, top: f32) {
        let height = style.height();
        let mut runs = Vec::new();
        let mut y = top;
        let lines = lines(spans, column.width);
        self.cuts.push(top);
        self.cuts
            .extend((2..lines.len().saturating_sub(1)).map(|line| top + line as f32 * height));
        for line in lines {
            let aside = if column.centered {
                (column.width - line.width) / 2.0
            } else {
                0.0
            };
            let mut x = column.x + aside;
            for run in line.runs {
                let width = run.width();
                runs.push(Placed {
                    x,
                    top: y,
                    height,
                    ascent: style.ascent(),
                    run,
                });
                x += width;
            }
            y += height;
        }
        self.height = self.height.max(y).max(top + height);
        if !runs.is_empty() {
            self.texts.push(Text { role, runs });
        }
    }

    /// The same with another one below.
    pub fn then(mut self, mut below: Self) -> Self {
        below.move_by(0.0, self.height);
        self.height += below.height;
        self.texts.append(&mut below.texts);
        self.rules.append(&mut below.rules);
        self
    }

    pub fn move_by(&mut self, x: f32, y: f32) {
        for placed in self.texts.iter_mut().flat_map(|text| &mut text.runs) {
            placed.x += x;
            placed.top += y;
        }
        for rule in &mut self.rules {
            rule.x += x;
            rule.top += y;
        }
    }

    /// Takes off what stands below a height. A text that goes on there is a text of its own.
    fn split_off(&mut self, at: f32) -> Self {
        let mut below = Self::space(self.height - at);
        for Text { role, runs } in std::mem::take(&mut self.texts) {
            let (stays, goes) = runs.into_iter().partition::<Vec<_>, _>(|run| run.top < at);
            let parts = [(&mut self.texts, stays), (&mut below.texts, goes)];
            for (texts, runs) in parts.into_iter().filter(|(_, runs)| !runs.is_empty()) {
                texts.push(Text { role, runs });
            }
        }
        below.flows = self.flows;
        below.cuts = self.cuts.iter().map(|cut| cut - at).collect();
        below.move_by(0.0, -at);
        self.height = at;
        below
    }

    /// The lowest place in this room where it may be cut.
    fn cut(&self, room: f32) -> Option<f32> {
        let cuts = self
            .cuts
            .iter()
            .copied()
            .filter(|cut| self.flows && *cut > 0.0 && *cut <= room);
        cuts.reduce(f32::max)
    }

    /// Where the first line begins that has no room, for what is taller than a page.
    fn overflow(&self, room: f32) -> Option<f32> {
        let runs = self.texts.iter().flat_map(|text| &text.runs);
        let over = runs.filter(|run| run.top + run.height > room && run.top > 0.0);
        over.map(|run| run.top).reduce(f32::min)
    }
}

/// Shares out blocks among pages with this much room each.
pub fn pages(mut blocks: Vec<Block>, room: f32) -> Vec<Block> {
    let mut pages = Vec::new();
    while !blocks.is_empty() {
        let (mut used, mut whole) = (0.0, 0);
        // After how many blocks the page may end, and above which height it may not.
        let (mut end, mut together) = (None, 0.0);
        for block in &blocks {
            if used + block.height > room {
                break;
            }
            used += block.height;
            whole += 1;
            if block.ahead == 0.0 && used >= together {
                end = Some(whole);
            } else if block.ahead > 0.0 && end.is_some() {
                together = used + block.ahead;
            }
        }
        if let Some(next) = blocks.get_mut(whole) {
            let cut = next.cut(room - used).filter(|_| together <= room);
            if let Some(at) = cut.or_else(|| next.overflow(room).filter(|_| whole == 0)) {
                let rest = next.split_off(at);
                whole += 1;
                blocks.insert(whole, rest);
            } else {
                whole = end.unwrap_or(whole).max(1);
            }
        }
        pages.push(blocks.drain(..whole).fold(Block::default(), Block::then));
    }
    pages
}
