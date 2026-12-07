use css::{Component, Sheet};

const THEME: &str = r#"
:root {
  --color-primary: #0066ff;
  --color-danger: rgb(211 47 47);
  --color-surface: white;
  --space-small: 4px;
  --space-large: 1.5rem;
  --font-body: system-ui, sans-serif;
}

[data-theme="dark"] {
  --color-surface: #121212;
  --color-primary: hsl(217 100% 65%);
}
"#;

fn main() {
    let sheet = Sheet::parse(THEME).unwrap();

    for rule in sheet.rules() {
        println!("{}", rule.prelude().trim());

        for declaration in rule.declarations() {
            let kind = match declaration.value().single() {
                Some(Component::Color(color)) => format!("color {color}"),
                Some(Component::Dimension(value, unit)) => format!("length {value} {unit:?}"),
                _ => "other".to_owned(),
            };

            println!(
                "  {:<16} {:<22} {kind}",
                declaration.name(),
                declaration.value_text().trim()
            );
        }
    }
}
