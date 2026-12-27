//! The four templates. Each is one column of real text, drawn in the order it is read, because that is what programs
//! that read resumes get right: no tables, icons or text in the margins, and a job's title comes before its dates.

use crate::font::Face;
use crate::lines::Style;
use crate::page::Column;
use resume::Template;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Section {
    Summary,
    Work,
    Education,
    Projects,
    Skills,
    Certificates,
    Languages,
}
use Section::{Certificates, Education, Languages, Projects, Skills, Summary, Work};

/// The line of a heading.
pub struct Line {
    pub thick: f32,
    pub color: [u8; 3],
    /// Between it and the heading.
    pub gap: f32,
    pub above: bool,
}

/// What stands at the top of a job, a degree or a project.
pub enum Head {
    /// The dates at the right of the title, then who and the grade on lines of their own.
    Lines {
        title: Style,
        by: Style,
        dates: Style,
        grade: Style,
    },
    /// All on one line, with the dates at the right.
    Line { title: Style, by: Style, dates: Style },
    /// The dates in a margin of their own, as in a German Lebenslauf. Names of groups stand there too.
    Margin { title: Style, by: Style, margin: Style },
}

pub struct Design {
    pub order: [Section; 7],
    pub faces: &'static [Face],
    /// Beside the text, and above and below it.
    pub margin: (f32, f32),
    pub name: Style,
    pub label: Style,
    /// Above the label.
    pub label_gap: f32,
    pub contact: Style,
    /// Name, label and contact.
    pub centered: bool,
    pub heading: Style,
    /// Above and below a heading with its line.
    pub around_heading: (f32, f32),
    pub line: Option<Line>,
    pub text: Style,
    pub strong: Style,
    pub mark: Style,
    pub head: Head,
    /// Between two entries of a section, two rows, two points, and above the first point.
    pub between: f32,
    pub row_gap: f32,
    pub point_gap: f32,
    pub first_point_gap: f32,
    pub indent: f32,
}

/// The margin of the dates, and the column of their text in it.
pub const MARGIN: f32 = 104.0;
pub const ASIDE: Column = Column {
    x: 0.0,
    width: MARGIN - 10.0,
    centered: false,
};

const fn style(face: Face, size: f32, line: f32, color: u32) -> Style {
    let [_, r, g, b] = color.to_be_bytes();
    Style {
        face,
        size,
        line,
        color: [r, g, b],
    }
}

pub fn design(template: Template) -> &'static Design {
    match template {
        Template::Classic => &CLASSIC,
        Template::Modern => &MODERN,
        Template::Compact => &COMPACT,
        Template::Timeline => &TIMELINE,
    }
}

/// Law, finance, public service, or anyone unsure.
static CLASSIC: Design = {
    use Face::{Serif, SerifBold, SerifItalic};
    const INK: u32 = 0x1a1a1a;
    Design {
        order: [Summary, Work, Education, Projects, Skills, Certificates, Languages],
        faces: &[Serif, SerifItalic, SerifBold],
        margin: (56.0, 44.0),
        name: style(SerifBold, 23.0, 1.2, INK),
        label: style(Serif, 11.0, 1.4, INK),
        label_gap: 0.0,
        contact: style(Serif, 9.5, 1.45, INK),
        centered: true,
        heading: style(SerifBold, 11.5, 1.2, 0x111111),
        around_heading: (12.0, 5.0),
        line: Some(Line {
            thick: 0.6,
            color: [0x1a; 3],
            gap: 2.0,
            above: false,
        }),
        text: style(Serif, 10.0, 1.38, INK),
        strong: style(SerifBold, 10.0, 1.38, INK),
        mark: style(Serif, 10.0, 1.38, INK),
        head: Head::Lines {
            title: style(SerifBold, 10.5, 1.3, INK),
            by: style(SerifItalic, 10.0, 1.35, INK),
            dates: style(Serif, 10.0, 1.36, INK),
            grade: style(Serif, 10.0, 1.35, INK),
        },
        between: 8.0,
        row_gap: 1.0,
        point_gap: 2.0,
        first_point_gap: 2.0,
        indent: 11.0,
    }
};

/// Product, design and technical work. Space does what lines do elsewhere.
static MODERN: Design = {
    use Face::{Sans, SansBold};
    const INK: u32 = 0x17191c;
    const ACCENT: u32 = 0x1f4e79;
    const GREY: u32 = 0x4a4f55;
    Design {
        order: [Summary, Work, Projects, Education, Skills, Certificates, Languages],
        faces: &[Sans, SansBold],
        margin: (54.0, 46.0),
        name: style(SansBold, 25.0, 1.12, INK),
        label: style(Sans, 12.5, 1.4, ACCENT),
        label_gap: 1.0,
        contact: style(Sans, 9.0, 1.6, GREY),
        centered: false,
        heading: style(SansBold, 12.5, 1.2, ACCENT),
        around_heading: (15.0, 5.0),
        line: None,
        text: style(Sans, 9.25, 1.5, INK),
        strong: style(SansBold, 9.25, 1.5, INK),
        mark: style(Sans, 9.25, 1.5, ACCENT),
        head: Head::Lines {
            title: style(SansBold, 10.0, 1.4, INK),
            by: style(Sans, 9.5, 1.45, GREY),
            dates: style(Sans, 9.0, 1.55, GREY),
            grade: style(Sans, 9.5, 1.45, GREY),
        },
        between: 9.0,
        row_gap: 1.0,
        point_gap: 2.0,
        first_point_gap: 2.5,
        indent: 11.0,
    }
};

/// Long or technical careers: skills first, one line for each job, little space.
static COMPACT: Design = {
    use Face::{Narrow, NarrowBold};
    const INK: u32 = 0x111111;
    Design {
        order: [Summary, Skills, Work, Projects, Education, Certificates, Languages],
        faces: &[Narrow, NarrowBold],
        margin: (42.0, 36.0),
        name: style(NarrowBold, 18.0, 1.15, INK),
        label: style(Narrow, 10.5, 1.25, INK),
        label_gap: 0.0,
        contact: style(Narrow, 10.0, 1.35, INK),
        centered: false,
        heading: style(NarrowBold, 11.0, 1.15, INK),
        around_heading: (8.0, 2.5),
        line: Some(Line {
            thick: 0.5,
            color: [0x77; 3],
            gap: 3.0,
            above: true,
        }),
        text: style(Narrow, 10.0, 1.24, INK),
        strong: style(NarrowBold, 10.0, 1.24, INK),
        mark: style(Narrow, 10.0, 1.24, INK),
        head: Head::Line {
            title: style(NarrowBold, 10.25, 1.22, INK),
            by: style(Narrow, 10.25, 1.22, INK),
            dates: style(Narrow, 10.0, 1.25, INK),
        },
        between: 5.0,
        row_gap: 0.0,
        point_gap: 1.0,
        // Closer than this, some readers take the dates on the line above for a part of the first point.
        first_point_gap: 3.5,
        indent: 9.0,
    }
};

/// Dates in a margin of their own.
static TIMELINE: Design = {
    use Face::{Grid, GridBold};
    const INK: u32 = 0x111111;
    const SLATE: u32 = 0x50545a;
    Design {
        order: [Summary, Work, Education, Projects, Skills, Certificates, Languages],
        faces: &[Grid, GridBold],
        margin: (50.0, 48.0),
        name: style(GridBold, 22.0, 1.15, INK),
        label: style(Grid, 11.0, 1.4, INK),
        label_gap: 0.0,
        contact: style(Grid, 9.0, 1.55, SLATE),
        centered: false,
        heading: style(GridBold, 10.5, 1.25, INK),
        around_heading: (14.0, 6.0),
        line: Some(Line {
            thick: 1.0,
            color: [0x11; 3],
            gap: 4.0,
            above: true,
        }),
        text: style(Grid, 9.25, 1.45, INK),
        strong: style(GridBold, 9.25, 1.45, INK),
        mark: style(Grid, 9.25, 1.45, INK),
        head: Head::Margin {
            title: style(GridBold, 9.75, 1.385, INK),
            by: style(Grid, 9.5, 1.42, INK),
            margin: style(Grid, 9.0, 1.5, SLATE),
        },
        between: 9.0,
        row_gap: 2.0,
        point_gap: 2.0,
        first_point_gap: 2.0,
        indent: 10.0,
    }
};
