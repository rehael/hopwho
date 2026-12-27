//! The route as a table in plain text and in Markdown, for the clipboard.

use super::Hop;

const HEAD: [&str; 10] = [
    "hop", "host", "address", "loss", "sent", "best", "avg", "worst", "last", "network",
];

/// The cells of one hop, in the order of `HEAD`.
fn cells(hop: &Hop) -> [String; 10] {
    let ms = |v: Option<f32>| v.map_or("-".to_owned(), |v| format!("{v:.1}"));
    let answered = hop.received > 0;
    [
        hop.ttl.to_string(),
        hop.host().to_owned(),
        hop.addr.map_or("-".to_owned(), |a| a.to_string()),
        format!("{:.0}%", hop.loss()),
        hop.sent.to_string(),
        ms(answered.then_some(hop.best)),
        ms(hop.average()),
        ms(answered.then_some(hop.worst)),
        ms(hop.last),
        hop.network(),
    ]
}

impl Hop {
    /// The reverse name, or what to show in its place.
    pub fn host(&self) -> &str {
        match (&self.addr, self.name.as_deref()) {
            (None, _) => "no reply",
            (Some(_), Some("")) => "no reverse name",
            (Some(_), Some(name)) => name,
            (Some(_), None) => "…",
        }
    }

    /// The network that announces the hop, such as `AS5617 Orange Polska Spolka Akcyjna`.
    pub fn network(&self) -> String {
        self.origin
            .as_ref()
            .map(|o| format!("AS{} {}", o.asn, o.holder).trim_end().to_owned())
            .unwrap_or_default()
    }
}

/// Columns padded to the widest cell; numbers to the right.
pub fn text(hops: &[Hop]) -> String {
    let rows: Vec<[String; 10]> = hops.iter().map(cells).collect();
    let width = |i: usize| {
        rows.iter()
            .map(|row| row[i].chars().count())
            .chain([HEAD[i].chars().count()])
            .max()
            .unwrap_or(0)
    };
    let line = |row: &[&str; 10]| {
        let mut line = String::new();
        for (i, cell) in row.iter().enumerate() {
            let pad = " ".repeat(width(i).saturating_sub(cell.chars().count()));
            let text = i == 1 || i == 2 || i == 9;
            line.push_str(&if text {
                format!("{cell}{pad}  ")
            } else {
                format!("{pad}{cell}  ")
            });
        }
        format!("{}\n", line.trim_end())
    };
    let mut out = line(&HEAD);
    for row in &rows {
        out.push_str(&line(&row.each_ref().map(String::as_str)));
    }
    out
}

pub fn markdown(hops: &[Hop]) -> String {
    let mut out = format!("| {} |\n", HEAD.join(" | "));
    out.push_str("| ---: | --- | --- | ---: | ---: | ---: | ---: | ---: | ---: | --- |\n");
    for hop in hops {
        out.push_str(&format!("| {} |\n", cells(hop).join(" | ")));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::asn::Origin;

    #[test]
    fn tables() {
        let mut near = Hop {
            ttl: 1,
            addr: Some("192.168.1.1".parse().unwrap()),
            name: Some("router.home".into()),
            sent: 4,
            received: 3,
            last: None,
            best: 1.0,
            worst: 3.0,
            ..Hop::default()
        };
        near.total = 6.0;
        let silent = Hop {
            ttl: 2,
            sent: 4,
            ..Hop::default()
        };
        let far = Hop {
            ttl: 3,
            addr: Some("1.1.1.1".parse().unwrap()),
            name: Some(String::new()),
            origin: Some(Origin {
                asn: 13335,
                prefix: "1.1.1.0/24".into(),
                country: "US".into(),
                registry: "apnic".into(),
                holder: "Cloudflare, Inc.".into(),
            }),
            ..Hop::default()
        };
        let hops = [near, silent, far];
        assert_eq!(
            text(&hops),
            "hop  host             address      loss  sent  best  avg  worst  last  network\n  \
               1  router.home      192.168.1.1   25%     4   1.0  2.0    3.0     -\n  \
               2  no reply         -            100%     4     -    -      -     -\n  \
               3  no reverse name  1.1.1.1        0%     0     -    -      -     -  AS13335 Cloudflare, Inc.\n"
        );
        let markdown = markdown(&hops);
        assert_eq!(markdown.lines().count(), 5);
        assert!(
            markdown
                .contains("| 1 | router.home | 192.168.1.1 | 25% | 4 | 1.0 | 2.0 | 3.0 | - |  |")
        );
    }
}
