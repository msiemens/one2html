use crate::templates::notebook::Toc;
use crate::utils::{sanitize_output_filename, sanitize_path};
use crate::{Options, section, templates};
use color_eyre::eyre::Result;
use onenote_parser::FileSystem;
use onenote_parser::notebook::Notebook;
use onenote_parser::property::common::Color;
use onenote_parser::section::{Section, SectionEntry};
use palette::rgb::Rgb;
use palette::{Alpha, Darken, FromColor, Hsl, Saturate, Srgb};
use std::collections::HashSet;
use typed_path::TypedPath;

pub(crate) type RgbColor = Alpha<Rgb<palette::encoding::Srgb, u8>, f32>;

pub(crate) struct Renderer;

impl Renderer {
    pub fn new() -> Self {
        Renderer
    }

    pub fn render(
        &mut self,
        notebook: &Notebook,
        name: &str,
        options: Options,
        output_dir: TypedPath,
        fs: impl FileSystem,
    ) -> Result<()> {
        fs.make_dir(output_dir)?;

        let notebook_dir = output_dir.join(sanitize_path(name, fs)?);

        fs.make_dir(notebook_dir.to_path())?;

        let mut toc = Vec::new();
        let mut names = HashSet::new();

        for entry in notebook.entries() {
            self.walk_entry(
                entry,
                &mut names,
                notebook_dir.to_path(),
                output_dir,
                0,
                options,
                fs,
                &mut toc,
            )?;
        }

        let toc_html = templates::notebook::render(name, &toc)?;
        let toc_name = sanitize_output_filename(name, fs)? + ".html";
        let toc_file = output_dir.join(toc_name);

        fs.write_file(toc_file.to_path(), toc_html.as_bytes())?;

        Ok(())
    }

    #[allow(clippy::too_many_arguments)]
    fn walk_entry(
        &mut self,
        entry: &SectionEntry,
        names: &mut HashSet<String>,
        parent_dir: TypedPath,
        base_dir: TypedPath,
        depth: u32,
        options: Options,
        fs: impl FileSystem,
        toc: &mut Vec<Toc>,
    ) -> Result<()> {
        match entry {
            SectionEntry::Section(section) => {
                let name = claim_name(names, section.display_name(), fs)?;
                let rendered =
                    self.render_section(section, &name, parent_dir, base_dir, options, fs)?;
                toc.push(Toc::Section {
                    section: rendered,
                    depth,
                });
            }
            SectionEntry::SectionGroup(group) => {
                let group_dir = parent_dir.join(claim_name(names, group.display_name(), fs)?);
                fs.make_dir(group_dir.to_path())?;

                let mut group_names = HashSet::new();

                toc.push(Toc::GroupHeader {
                    name: group.display_name().to_string(),
                    depth,
                });

                for child in group.entries() {
                    self.walk_entry(
                        child,
                        &mut group_names,
                        group_dir.to_path(),
                        base_dir,
                        depth + 1,
                        options,
                        fs,
                        toc,
                    )?;
                }
            }
        }
        Ok(())
    }

    fn render_section(
        &mut self,
        section: &Section,
        name: &str,
        notebook_dir: TypedPath,
        base_dir: TypedPath,
        options: Options,
        fs: impl FileSystem,
    ) -> Result<templates::notebook::Section> {
        let mut renderer = section::Renderer::new();
        let path = renderer.render(section, name, notebook_dir, options, fs)?;

        Ok(templates::notebook::Section {
            name: section.display_name().to_string(),
            path: path.strip_prefix(base_dir)?.to_string_lossy().to_string(),
            color: section.color().map(prepare_color),
        })
    }
}

/// Picks a name for a section or section group that is free within its parent
/// directory, ignoring case. A section occupies both `name` (its directory) and
/// `name.html` (its table of contents), so both are reserved.
fn claim_name(taken: &mut HashSet<String>, name: &str, fs: impl FileSystem) -> Result<String> {
    let sanitized = sanitize_path(name, fs)?;
    let mut candidate = sanitized.clone();
    let mut i = 0;

    loop {
        let dir = candidate.to_lowercase();
        let toc = format!("{}.html", dir);

        if !taken.contains(&dir) && !taken.contains(&toc) {
            taken.extend([dir, toc]);

            return Ok(candidate);
        }

        i += 1;
        candidate = format!("{}_{}", sanitized, i);
    }
}

#[cfg(test)]
mod tests {
    use super::claim_name;
    use crate::test_utils::StubFs;
    use std::collections::HashSet;

    #[test]
    fn section_names_differing_only_in_case_do_not_collide() {
        let fs = StubFs { windows: false };
        let mut taken = HashSet::new();
        let mut name = |name| claim_name(&mut taken, name, fs).unwrap();

        assert_eq!(name("Work"), "Work");
        assert_eq!(name("work"), "work_1");
        assert_eq!(name("WORK"), "WORK_2");
        assert_eq!(name("work.HTML"), "work.HTML_1");
    }
}

fn prepare_color(color: Color) -> RgbColor {
    Alpha {
        alpha: color.alpha() as f32 / 255.0,
        color: Srgb::from_color(
            Hsl::from_color(Srgb::new(
                color.r() as f32 / 255.0,
                color.g() as f32 / 255.0,
                color.b() as f32 / 255.0,
            ))
            .darken(0.2)
            .saturate(1.0),
        )
        .into_format(),
    }
}
