//! The invented site draws and reads real PDFs, with what the real one does it with.
use contract::{Reply, ResumeDocument, ResumeLook};
use invented::Outside;
use paper::Drawing;

pub struct Drawn;

impl Outside for Drawn {
    fn draw(&self, document: &ResumeDocument, look: &ResumeLook) -> Reply<Vec<u8>> {
        Ok(Drawing::new(document, look)?.pdf(self.now().date_naive()))
    }

    fn pictures(&self, document: &ResumeDocument, look: &ResumeLook) -> Reply<Vec<String>> {
        Ok(Drawing::new(document, look)?.pictures())
    }

    /// In this very program: the files are those of whoever works on the site.
    fn read(&self, pdf: &[u8]) -> Option<(ResumeDocument, Vec<String>)> {
        let read = resume::read::read_resume(pdf.to_vec())?;
        Some((read.document, read.unsure))
    }
}
