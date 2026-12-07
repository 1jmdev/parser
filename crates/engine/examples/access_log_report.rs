use std::collections::BTreeMap;

use engine::{Cursor, Interner, Key, Source, Span, classes};

classes! {
    LogBytes {
        Space = b' ',
        Quote = b'"',
        Newline = b'\n',
    }
}

const LOG: &str = r#"10.0.0.1 - - [07/Dec/2026:12:00:01 +0000] "GET / HTTP/1.1" 200 5120
10.0.0.2 - - [07/Dec/2026:12:00:02 +0000] "GET /api/users HTTP/1.1" 200 812
10.0.0.3 - - [07/Dec/2026:12:00:02 +0000] "POST /api/orders HTTP/1.1" 201 64
10.0.0.1 - - [07/Dec/2026:12:00:03 +0000] "GET /static/app.js HTTP/1.1" 200 48211
10.0.0.4 - - [07/Dec/2026:12:00:05 +0000] "GET /missing HTTP/1.1" 404 153
10.0.0.2 - - [07/Dec/2026:12:00:06 +0000] "GET /api/users HTTP/1.1" 500 97
10.0.0.5 - - [07/Dec/2026:12:00:07 +0000] "GET / HTTP/1.1" 200 5120
"#;

fn main() {
    let source = Source::padded(LOG).unwrap();
    let mut cursor = Cursor::new(&source);
    let mut interner = Interner::new();
    let mut paths: BTreeMap<_, (u32, u64)> = BTreeMap::new();
    let mut statuses: BTreeMap<_, u32> = BTreeMap::new();

    let mut line_start = 0;
    while line_start < source.len() {
        let line_end = cursor.seek(line_start, LogBytes::Newline);

        let request_start = cursor.seek(line_start, LogBytes::Quote) + 1;
        let request_end = cursor.seek(request_start, LogBytes::Quote);
        let path_start = cursor.seek(request_start, LogBytes::Space) + 1;
        let path_end = cursor.seek(path_start, LogBytes::Space);
        let status_end = cursor.seek(request_end + 2, LogBytes::Space);

        let path = interner.intern(
            &source,
            Span::new(path_start, path_end),
            Key::at(&source, path_start, path_end, false),
            false,
        );
        let status = source.text(Span::new(request_end + 2, status_end));
        let bytes: u64 = source
            .text(Span::new(status_end + 1, line_end))
            .parse()
            .unwrap();

        let entry = paths.entry(path).or_default();
        entry.0 += 1;
        entry.1 += bytes;
        *statuses.entry(status).or_default() += 1;

        line_start = line_end + 1;
    }

    println!("{:<18} {:>8} {:>8}", "path", "requests", "bytes");
    for (path, (requests, bytes)) in paths {
        let name = source.text(interner.span(path).unwrap());
        println!("{name:<18} {requests:>8} {bytes:>8}");
    }

    println!();
    for (status, count) in statuses {
        println!("status {status}: {count}");
    }
}
