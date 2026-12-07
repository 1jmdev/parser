use html::Document;

fn tree(text: &str) -> String {
    Document::parse(text).unwrap().to_string()
}

#[test]
fn implied_end_tags_follow_the_rule_table() {
    let cases = [
        (
            "<ul><li>a<li>b</ul><p>x",
            "<ul><li>a</li><li>b</li></ul><p>x</p>",
        ),
        ("<p>a<p>b", "<p>a</p><p>b</p>"),
        ("<p>a<div>b</div>", "<p>a</p><div>b</div>"),
        ("<p><b>a<div>b", "<p><b>a</b></p><div>b</div>"),
        ("<p><span>a<h1>b</h1>", "<p><span>a</span></p><h1>b</h1>"),
        ("<li><ul><li>x</ul>", "<li><ul><li>x</li></ul></li>"),
        ("<li><div>a<li>b", "<li><div>a</div></li><li>b</li>"),
        ("<li><a>a<li>b", "<li><a>a</a></li><li>b</li>"),
        (
            "<dl><dt>a<dd>b<dt>c</dl>",
            "<dl><dt>a</dt><dd>b</dd><dt>c</dt></dl>",
        ),
        (
            "<table><tr><td>1<td>2<tr><td>3</table>",
            "<table><tr><td>1</td><td>2</td></tr><tr><td>3</td></tr></table>",
        ),
        (
            "<table><thead><tr><th>h<tbody><tr><td>d</table>",
            "<table><thead><tr><th>h</th></tr></thead><tbody><tr><td>d</td></tr></tbody></table>",
        ),
        ("<td><div>a<td>b", "<td><div>a</div></td><td>b</td>"),
        (
            "<table><tr><td><table><tr><td>in</table>out</table>",
            "<table><tr><td><table><tr><td>in</td></tr></table>out</td></tr></table>",
        ),
        (
            "<select><option>a<option>b<optgroup><option>c</select>",
            "<select><option>a</option><option>b</option><optgroup><option>c</option></optgroup></select>",
        ),
        ("<h1>a<h2>b", "<h1>a</h1><h2>b</h2>"),
        ("<h1>a</h2>b", "<h1>a</h1>b"),
        (
            "<a href=1>x<a href=2>y",
            "<a href=\"1\">x</a><a href=\"2\">y</a>",
        ),
        ("<button>a<button>b", "<button>a</button><button>b</button>"),
        (
            "<ruby>a<rb>b<rt>c<rp>d</ruby>",
            "<ruby>a<rb>b</rb><rt>c</rt><rp>d</rp></ruby>",
        ),
        (
            "<head><title>t</title><div>x",
            "<head><title>t</title></head><div>x</div>",
        ),
    ];
    for (input, expected) in cases {
        assert_eq!(tree(input), expected, "{input}");
    }
}

#[test]
fn void_elements_never_take_children() {
    assert_eq!(
        tree("<br><img src=a>x<input>y"),
        "<br><img src=\"a\">x<input>y"
    );
    assert_eq!(tree("<p>a<br/>b</br>c"), "<p>a<br>b<br>c</p>");
}

#[test]
fn end_tags_without_open_elements_are_ignored() {
    assert_eq!(tree("a</div>b</span>"), "ab");
    assert_eq!(tree("</p>"), "<p></p>");
}

#[test]
fn misnested_end_tags_pop_through_inner_elements() {
    assert_eq!(tree("<b><i>x</b>y</i>"), "<b><i>x</i></b>y");
    assert_eq!(tree("<div><span>x</div>y"), "<div><span>x</span></div>y");
}

#[test]
fn ordinary_end_tags_stop_at_special_elements() {
    assert_eq!(
        tree("<span><div>x</span>y</div>"),
        "<span><div>xy</div></span>"
    );
}

#[test]
fn body_and_html_end_tags_keep_content_inside() {
    assert_eq!(
        tree("<html><body><p>a</body></html><p>b"),
        "<html><body><p>a</p><p>b</p></body></html>"
    );
}

#[test]
fn nested_forms_are_ignored() {
    assert_eq!(tree("<form><form>x</form>"), "<form>x</form>");
}

#[test]
fn foreign_content_honors_self_closing_tags() {
    assert_eq!(
        tree("<svg><path d=\"1\"/><circle/></svg><div/>x"),
        "<svg><path d=\"1\"></path><circle></circle></svg><div>x</div>"
    );
}

#[test]
fn unclosed_elements_close_at_end_of_input() {
    let document = Document::parse("<div><section><p>x").unwrap();
    assert_eq!(document.ends(), [4, 4, 4, 4]);
}
