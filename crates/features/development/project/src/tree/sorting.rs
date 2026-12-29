use super::{Node, NodeKind};
use std::cmp::Ordering;

pub(super) fn compare(a: &Node, b: &Node) -> Ordering {
    let folder = |n: &Node| n.kind == NodeKind::Folder;
    folder(b)
        .cmp(&folder(a))
        .then_with(|| natural(a.name.as_encoded_bytes(), b.name.as_encoded_bytes()))
        .then_with(|| a.name.cmp(&b.name))
}

// Compare ASCII number runs without converting the filename to UTF-8 or parsing a bounded integer.
fn natural(mut a: &[u8], mut b: &[u8]) -> Ordering {
    while let (Some(&left), Some(&right)) = (a.first(), b.first()) {
        let order = if left.is_ascii_digit() && right.is_ascii_digit() {
            let x = number(&mut a);
            let y = number(&mut b);
            x.len().cmp(&y.len()).then_with(|| x.cmp(y))
        } else {
            a = &a[1..];
            b = &b[1..];
            left.to_ascii_lowercase().cmp(&right.to_ascii_lowercase())
        };
        if order != Ordering::Equal {
            return order;
        }
    }
    a.len().cmp(&b.len())
}

fn number<'a>(input: &mut &'a [u8]) -> &'a [u8] {
    let end = input.iter().position(|c| !c.is_ascii_digit()).unwrap_or(input.len());
    let (digits, rest) = input.split_at(end);
    *input = rest;
    &digits[digits.iter().position(|c| *c != b'0').unwrap_or(end)..]
}
