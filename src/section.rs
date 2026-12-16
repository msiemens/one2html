use crate::utils::sanitize_path;
use crate::{Options, page, templates};
use color_eyre::eyre::Result;
use onenote_parser::FileSystem;
use onenote_parser::section::Section;
use std::collections::HashSet;
use typed_path::{TypedPath, TypedPathBuf};

pub(crate) struct Renderer {
    // Names are stored lowercased, as NTFS and (by default) APFS are
    // case-insensitive.
    files: HashSet<String>,
    pages: HashSet<String>,
}

impl Renderer {
    pub fn new() -> Self {
        Renderer {
            files: Default::default(),
            pages: Default::default(),
        }
    }

    /// Reserves an asset filename. Returns `false` if it is already taken.
    pub(crate) fn claim_file(&mut self, filename: &str) -> bool {
        self.files.insert(filename.to_lowercase())
    }

    pub fn render(
        &mut self,
        section: &Section,
        name: &str,
        output_dir: TypedPath,
        options: Options,
        fs: impl FileSystem,
    ) -> Result<TypedPathBuf> {
        let section_dir = output_dir.join(name);

        fs.make_dir(section_dir.to_path())?;

        let mut entries: Vec<templates::section::Entry> = Vec::new();
        let mut fallback_title_index = 0;

        for page_series in section.page_series() {
            for page in page_series.pages() {
                let title = page
                    .title_text()
                    .map(|s| s.to_string())
                    .filter(|s| !s.trim().is_empty())
                    .unwrap_or_else(|| {
                        fallback_title_index += 1;

                        format!("Untitled Page {}", fallback_title_index)
                    });

                let file_name = title.trim().replace("/", "_");
                let file_name = self.determine_page_filename(&file_name, fs)?;
                let file_name = sanitize_path(&(file_name + ".html"), fs)?;

                let output_file = section_dir.join(file_name);

                let mut renderer = page::Renderer::new(section_dir.clone(), self, options, fs);
                let output = renderer.render_page(page)?;

                fs.write_file(output_file.to_path(), output.as_bytes())?;

                entries.push(templates::section::Entry {
                    name: title,
                    path: output_file
                        .strip_prefix(output_dir)?
                        .to_string_lossy()
                        .to_string(),
                    level: page.level(),
                    is_warnings: false,
                });
            }
        }

        let warnings = section.report().warnings();
        if options.warnings && !warnings.is_empty() {
            let stem = self.determine_page_filename("Warnings", fs)?;
            let filename = sanitize_path(&(stem + ".html"), fs)?;
            let warnings_path = section_dir.join(&filename);

            let warning_entries: Vec<templates::warnings::Entry> = warnings
                .iter()
                .map(|w| templates::warnings::Entry {
                    page: w
                        .page()
                        .map(|(_, title)| title)
                        .unwrap_or("(section-level)"),
                    message: w.message(),
                })
                .collect();

            let html = templates::warnings::render(section.display_name(), &warning_entries)?;
            fs.write_file(warnings_path.to_path(), html.as_bytes())?;

            entries.push(templates::section::Entry {
                name: "\u{26A0} Conversion Warnings".to_string(),
                path: warnings_path
                    .strip_prefix(output_dir)?
                    .to_string_lossy()
                    .to_string(),
                level: 0,
                is_warnings: true,
            });
        }

        let toc_html = templates::section::render(section.display_name(), &entries)?;
        let toc_file = output_dir.join(format!("{}.html", name));

        fs.write_file(toc_file.to_path(), toc_html.as_bytes())?;

        Ok(section_dir)
    }

    pub(crate) fn determine_page_filename(
        &mut self,
        filename: &str,
        fs: impl FileSystem,
    ) -> Result<String> {
        let sanitized = sanitize_path(filename, fs)?;
        let mut current_filename = sanitized.clone();
        let mut i = 0;

        loop {
            if self.pages.insert(current_filename.to_lowercase()) {
                return Ok(current_filename);
            }

            i += 1;

            current_filename = format!("{}_{}", sanitized, i);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::Renderer;
    use crate::test_utils::StubFs;

    #[test]
    fn page_names_differing_only_in_case_do_not_collide() {
        let fs = StubFs { windows: false };
        let mut renderer = Renderer::new();
        let mut name = |title| renderer.determine_page_filename(title, fs).unwrap();

        assert_eq!(name("Notes"), "Notes");
        assert_eq!(name("notes"), "notes_1");
        assert_eq!(name("NOTES_1"), "NOTES_1_1");
        assert_eq!(name("Übersicht"), "Übersicht");
        assert_eq!(name("übersicht"), "übersicht_1");
    }
}
