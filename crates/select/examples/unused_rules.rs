use css::{RuleKind, Sheet};
use html::Document;
use select::Matcher;

const PAGE: &str = r#"
<header class="site-header"><nav><a class="logo" href="/">Shop</a></nav></header>
<main>
  <ul class="products">
    <li class="product"><h3>Keyboard</h3><span class="price">$49</span></li>
    <li class="product sale"><h3>Mouse</h3><span class="price">$19</span></li>
  </ul>
</main>
"#;

const STYLESHEET: &str = r#"
.site-header { background: #111 }
.site-header .logo { color: white }
.sidebar { width: 240px }
.products { display: grid }
.product.sale .price { color: red }
.product.sold-out { opacity: 0.5 }
.modal, .modal-backdrop { position: fixed }
footer a { color: gray }
"#;

fn main() {
    let document = Document::parse(PAGE).unwrap();
    let sheet = Sheet::parse(STYLESHEET).unwrap();

    for rule in sheet.rules().filter(|rule| rule.kind() == RuleKind::Style) {
        let matcher = Matcher::new(&document, rule.selectors().unwrap());
        let matches = matcher.select_all().len();
        let status = if matches == 0 { "unused" } else { "used" };

        println!("{status:<7} {matches} {}", rule.prelude().trim());
    }
}
