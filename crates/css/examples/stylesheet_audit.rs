use std::collections::BTreeMap;

use css::{Component, RuleKind, Sheet};

const STYLESHEET: &str = r#"
:root { --brand: #0066ff; --radius: 4px }

body { margin: 0; color: #333; font-family: system-ui, sans-serif }
a { color: #0066ff; text-decoration: none }
a:hover { text-decoration: underline }

.button { padding: 8px 16px; color: white; background: #0066ff; border-radius: 4px }
.button.danger { background: #d32f2f !important }
#checkout .button:not(.disabled) { background: #2e7d32 }

@media (max-width: 600px) {
  .button { padding: 12px; width: 100% }
}

@keyframes fade { from { opacity: 0 } to { opacity: 1 } }
"#;

fn main() {
    let sheet = Sheet::parse(STYLESHEET).unwrap();
    let mut properties: BTreeMap<_, u32> = BTreeMap::new();
    let mut colors: BTreeMap<_, u32> = BTreeMap::new();
    let mut important = Vec::new();

    for rule in sheet.rules() {
        for declaration in rule.declarations() {
            *properties.entry(declaration.name()).or_default() += 1;

            if declaration.important() {
                important.push(format!(
                    "{} {{ {} }}",
                    rule.prelude().trim(),
                    declaration.name()
                ));
            }

            for component in declaration.value().components() {
                if let Component::Color(color) = component {
                    *colors.entry(color.to_string()).or_default() += 1;
                }
            }
        }
    }

    println!(
        "{} rules, {} declarations",
        sheet.rule_count(),
        sheet.declaration_count()
    );

    println!("\nproperties:");
    for (name, count) in &properties {
        println!("  {name:<18} {count}");
    }

    println!("\ncolors:");
    for (color, count) in &colors {
        println!("  {color} used {count}x");
    }

    println!("\n!important:");
    for entry in &important {
        println!("  {entry}");
    }

    println!("\nselectors by specificity:");
    let mut selectors: Vec<_> = sheet
        .rules()
        .filter(|rule| rule.kind() == RuleKind::Style)
        .filter_map(|rule| rule.selectors())
        .flat_map(|list| list.selectors())
        .map(|selector| (selector.specificity(), selector.to_string()))
        .collect();
    selectors.sort_by_key(|(specificity, _)| std::cmp::Reverse(*specificity));

    for (specificity, selector) in selectors {
        println!(
            "  ({},{},{}) {selector}",
            specificity.ids, specificity.classes, specificity.types
        );
    }
}
