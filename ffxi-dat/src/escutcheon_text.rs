use crate::{menu_text::MenuTextTable, DatRoot};

/// November equipment summary and objective tables, identified in
/// docs/escutcheon-display-research-20261202.md.
pub struct EscutcheonText {
    summaries: MenuTextTable,
    objectives: MenuTextTable,
}

impl EscutcheonText {
    pub fn open(root: &DatRoot) -> Self {
        Self {
            summaries: MenuTextTable::open_from_root(root, 55688),
            objectives: MenuTextTable::open_from_root(root, 55692),
        }
    }

    pub fn summary(&self, hundredths: u16) -> Option<String> {
        let template = self.summaries.get(61)?;
        Some(
            template
                .replacen("%d", &(hundredths / 100).to_string(), 1)
                .replacen("%02d", &format!("{:02}", hundredths % 100), 1)
                .replace("%%", "%"),
        )
    }

    pub fn objective_lines(&self, penalty: u8, objective: u8) -> Vec<String> {
        let mut lines = Vec::new();
        if penalty != 0 {
            if let Some(template) = self.objectives.get(1998) {
                lines.push(template.replacen("%+d", &format!("-{penalty}"), 1));
            }
        }
        if objective != 0 {
            for id in [1949, 1949 + u16::from(objective)] {
                if let Some(line) = self.objectives.get(id) {
                    lines.push(line.to_owned());
                }
            }
        }
        lines
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn escutcheon_text_uses_the_install_formats_and_objective_mapping() {
        let Some(root) = crate::archive::open_test_install() else {
            return;
        };
        // The summary and objective tables exist on retail only; the HorizonXI install has no entry for these ids.
        if !crate::archive::is_retail_test_install(&root) {
            return;
        }
        let table = EscutcheonText::open(&root);
        assert_eq!(
            table.summary(8333).as_deref(),
            Some("Craftsmanship: 83.33%")
        );
        assert_eq!(table.summary(5).as_deref(), Some("Craftsmanship: 0.05%"));
        assert_eq!(
            table.objective_lines(5, 2),
            [
                "Synthesis success rate -5",
                "For craftsmanship upgrade:",
                "Craft between 6:00 and 17:59"
            ]
        );
        assert_eq!(
            table.objective_lines(0, 29),
            ["For craftsmanship upgrade:", "1979"]
        );
        assert_eq!(table.objective_lines(5, 0), ["Synthesis success rate -5"]);
        assert!(table.objective_lines(0, 0).is_empty());
    }
}
