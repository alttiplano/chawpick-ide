use std::f32::consts::TAU;

// Subpixel samples per axis when rasterizing the logo path into the coverage mask.
const SUPERSAMPLE: usize = 4;

// ----------------------------- MARK: Types

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum LogoError {
    MissingLogoPath,
    EmptyPath,
    UnsupportedCommand(char),
    MalformedPath,
    EmptyMask,
    InvalidOutline,
}

#[derive(Clone, Copy)]
struct Edge {
    x0: f32,
    y0: f32,
    x1: f32,
    y1: f32,
}

// ----------------------------- MARK: Extraction and rasterization

/// Extracts the `d` attribute from `<path id="logo" ...>` without parsing unrelated icon elements.
pub(super) fn extract_logo_path(svg: &str) -> Result<&str, LogoError> {
    let mut rest = svg;
    while let Some(start) = rest.find("<path") {
        let after = &rest[start..];
        let Some(end) = after.find('>') else {
            return Err(LogoError::MissingLogoPath);
        };
        let tag = &after[..end];
        let after_name = tag.as_bytes().get(5).copied();
        if after_name.is_some_and(|b| b.is_ascii_whitespace()) && find_attribute(tag, "id") == Some("logo") {
            let path = find_attribute(tag, "d").ok_or(LogoError::MissingLogoPath)?;
            if path.trim().is_empty() {
                return Err(LogoError::EmptyPath);
            }
            return Ok(path);
        }
        rest = &after[end + 1..];
    }
    Err(LogoError::MissingLogoPath)
}

/// Parses and rasterizes an SVG path in 100×100 logo coordinates using the even-odd fill rule.
pub(super) fn rasterize_path(d: &str, size: usize) -> Result<Vec<u8>, LogoError> {
    if size == 0 {
        return Err(LogoError::EmptyMask);
    }
    let edges = parse_edges(d)?;
    let sub_size = size * SUPERSAMPLE;
    let inv_scale = 100.0 / sub_size as f32;
    let sub_scale = sub_size as f32 / 100.0;
    let mut coverage = vec![0u16; size * size];
    let mut crossings = Vec::with_capacity(16);

    for sub_y in 0..sub_size {
        let y = (sub_y as f32 + 0.5) * inv_scale;
        crossings.clear();
        for edge in &edges {
            if (edge.y0 <= y && edge.y1 > y) || (edge.y1 <= y && edge.y0 > y) {
                let t = (y - edge.y0) / (edge.y1 - edge.y0);
                crossings.push(edge.x0 + t * (edge.x1 - edge.x0));
            }
        }
        crossings.sort_unstable_by(f32::total_cmp);

        let row_offset = (sub_y / SUPERSAMPLE) * size;
        for &[left, right] in crossings.as_chunks::<2>().0 {
            let start = ((left * sub_scale - 0.5).ceil() as isize).clamp(0, sub_size as isize) as usize;
            let end = ((right * sub_scale - 0.5).floor() as isize + 1).clamp(0, sub_size as isize) as usize;
            for sub_x in start..end {
                coverage[row_offset + sub_x / SUPERSAMPLE] += 1;
            }
        }
    }

    let max_cov = (SUPERSAMPLE * SUPERSAMPLE) as u32;
    Ok(coverage
        .into_iter()
        .map(|cov| ((cov as u32 * 255 + max_cov / 2) / max_cov) as u8)
        .collect())
}

fn find_attribute<'a>(tag: &'a str, name: &str) -> Option<&'a str> {
    let bytes = tag.as_bytes();
    let needle = name.as_bytes();
    let mut i = 1;
    while i + needle.len() + 2 <= bytes.len() {
        if bytes[i - 1].is_ascii_whitespace() && &bytes[i..i + needle.len()] == needle {
            let eq = i + needle.len();
            if bytes[eq] == b'=' {
                let quote = *bytes.get(eq + 1)?;
                if quote == b'"' || quote == b'\'' {
                    let start = eq + 2;
                    let end = tag[start..].find(quote as char)? + start;
                    return Some(&tag[start..end]);
                }
            }
        }
        i += 1;
    }
    None
}

// ----------------------------- MARK: Path parser

fn parse_edges(d: &str) -> Result<Vec<Edge>, LogoError> {
    if d.trim().is_empty() {
        return Err(LogoError::EmptyPath);
    }
    let mut edges = Vec::new();
    let mut cursor = PathCursor::new(d);
    let mut cmd = b' ';
    let mut current = (0.0f32, 0.0f32);
    let mut start = (0.0f32, 0.0f32);

    while cursor.skip_separators() {
        if let Some(next_cmd) = cursor.take_command() {
            cmd = next_cmd;
        } else if cmd == b' ' {
            return Err(LogoError::MalformedPath);
        }

        match cmd {
            b'M' => {
                let x = cursor.take_number().ok_or(LogoError::MalformedPath)?;
                let y = cursor.take_number().ok_or(LogoError::MalformedPath)?;
                current = (x, y);
                start = current;
                // Coordinate pairs following M are implicit LineTo commands per SVG spec.
                cmd = b'L';
            }
            b'L' => {
                let x = cursor.take_number().ok_or(LogoError::MalformedPath)?;
                let y = cursor.take_number().ok_or(LogoError::MalformedPath)?;
                push_edge(&mut edges, current, (x, y));
                current = (x, y);
            }
            b'Q' => {
                let cx = cursor.take_number().ok_or(LogoError::MalformedPath)?;
                let cy = cursor.take_number().ok_or(LogoError::MalformedPath)?;
                let x = cursor.take_number().ok_or(LogoError::MalformedPath)?;
                let y = cursor.take_number().ok_or(LogoError::MalformedPath)?;
                flatten_quad(&mut edges, current, (cx, cy), (x, y));
                current = (x, y);
            }
            b'A' => {
                let rx = cursor.take_number().ok_or(LogoError::MalformedPath)?;
                let ry = cursor.take_number().ok_or(LogoError::MalformedPath)?;
                let rot = cursor.take_number().ok_or(LogoError::MalformedPath)?;
                let large = cursor.take_flag().ok_or(LogoError::MalformedPath)?;
                let sweep = cursor.take_flag().ok_or(LogoError::MalformedPath)?;
                let x = cursor.take_number().ok_or(LogoError::MalformedPath)?;
                let y = cursor.take_number().ok_or(LogoError::MalformedPath)?;
                flatten_arc(&mut edges, current, (rx, ry), rot, large, sweep, (x, y));
                current = (x, y);
            }
            b'Z' | b'z' => {
                push_edge(&mut edges, current, start);
                current = start;
                cmd = b' ';
            }
            other if other.is_ascii_alphabetic() => {
                return Err(LogoError::UnsupportedCommand(other as char));
            }
            _ => return Err(LogoError::MalformedPath),
        }
    }

    if edges.is_empty() {
        return Err(LogoError::EmptyMask);
    }
    Ok(edges)
}

fn push_edge(edges: &mut Vec<Edge>, from: (f32, f32), to: (f32, f32)) {
    if (from.1 - to.1).abs() > 1e-6 {
        edges.push(Edge {
            x0: from.0,
            y0: from.1,
            x1: to.0,
            y1: to.1,
        });
    }
}

fn flatten_quad(edges: &mut Vec<Edge>, p0: (f32, f32), p1: (f32, f32), p2: (f32, f32)) {
    const STEPS: usize = 24;
    let mut prev = p0;
    for step in 1..=STEPS {
        let t = step as f32 / STEPS as f32;
        let u = 1.0 - t;
        let x = u * u * p0.0 + 2.0 * u * t * p1.0 + t * t * p2.0;
        let y = u * u * p0.1 + 2.0 * u * t * p1.1 + t * t * p2.1;
        push_edge(edges, prev, (x, y));
        prev = (x, y);
    }
}

fn flatten_arc(
    edges: &mut Vec<Edge>,
    from: (f32, f32),
    radii: (f32, f32),
    x_axis_rotation_deg: f32,
    large_arc: bool,
    sweep: bool,
    to: (f32, f32),
) {
    let (mut rx, mut ry) = (radii.0.abs(), radii.1.abs());
    if rx < 1e-6 || ry < 1e-6 || ((from.0 - to.0).abs() < 1e-6 && (from.1 - to.1).abs() < 1e-6) {
        push_edge(edges, from, to);
        return;
    }

    let phi = x_axis_rotation_deg.to_radians();
    let (sin_p, cos_p) = phi.sin_cos();
    let dx2 = (from.0 - to.0) * 0.5;
    let dy2 = (from.1 - to.1) * 0.5;
    let x1p = cos_p * dx2 + sin_p * dy2;
    let y1p = -sin_p * dx2 + cos_p * dy2;

    let lambda = (x1p * x1p) / (rx * rx) + (y1p * y1p) / (ry * ry);
    if lambda > 1.0 {
        let scale = lambda.sqrt();
        rx *= scale;
        ry *= scale;
    }

    let rx2 = rx * rx;
    let ry2 = ry * ry;
    let num = (rx2 * ry2 - rx2 * y1p * y1p - ry2 * x1p * x1p).max(0.0);
    let den = (rx2 * y1p * y1p + ry2 * x1p * x1p).max(1e-12);
    let sign = if large_arc == sweep { -1.0 } else { 1.0 };
    let coef = sign * (num / den).sqrt();
    let cxp = coef * (rx * y1p / ry);
    let cyp = coef * -(ry * x1p / rx);

    let cx = cos_p * cxp - sin_p * cyp + (from.0 + to.0) * 0.5;
    let cy = sin_p * cxp + cos_p * cyp + (from.1 + to.1) * 0.5;

    let ux = (x1p - cxp) / rx;
    let uy = (y1p - cyp) / ry;
    let vx = (-x1p - cxp) / rx;
    let vy = (-y1p - cyp) / ry;

    let theta1 = vec_angle(1.0, 0.0, ux, uy);
    let mut dtheta = vec_angle(ux, uy, vx, vy);
    if !sweep && dtheta > 0.0 {
        dtheta -= TAU;
    } else if sweep && dtheta < 0.0 {
        dtheta += TAU;
    }

    let steps = ((dtheta.abs() / (TAU / 64.0)).ceil() as usize).clamp(8, 64);
    let mut prev = from;
    for step in 1..=steps {
        let angle = theta1 + dtheta * (step as f32 / steps as f32);
        let (sa, ca) = angle.sin_cos();
        let x = cos_p * (rx * ca) - sin_p * (ry * sa) + cx;
        let y = sin_p * (rx * ca) + cos_p * (ry * sa) + cy;
        let next = if step == steps { to } else { (x, y) };
        push_edge(edges, prev, next);
        prev = next;
    }
}

fn vec_angle(ux: f32, uy: f32, vx: f32, vy: f32) -> f32 {
    (ux * vy - uy * vx).atan2(ux * vx + uy * vy)
}

struct PathCursor<'a> {
    bytes: &'a [u8],
    pos: usize,
}

impl<'a> PathCursor<'a> {
    fn new(text: &'a str) -> Self {
        Self {
            bytes: text.as_bytes(),
            pos: 0,
        }
    }

    fn skip_separators(&mut self) -> bool {
        while self.pos < self.bytes.len() && matches!(self.bytes[self.pos], b' ' | b'\t' | b'\n' | b'\r' | b',') {
            self.pos += 1;
        }
        self.pos < self.bytes.len()
    }

    fn take_command(&mut self) -> Option<u8> {
        let byte = *self.bytes.get(self.pos)?;
        if byte.is_ascii_alphabetic() {
            self.pos += 1;
            Some(byte)
        } else {
            None
        }
    }

    fn take_flag(&mut self) -> Option<bool> {
        self.skip_separators();
        let byte = *self.bytes.get(self.pos)?;
        match byte {
            b'0' => {
                self.pos += 1;
                Some(false)
            }
            b'1' => {
                self.pos += 1;
                Some(true)
            }
            _ => None,
        }
    }

    fn take_number(&mut self) -> Option<f32> {
        self.skip_separators();
        let start = self.pos;
        if self.pos < self.bytes.len() && matches!(self.bytes[self.pos], b'+' | b'-') {
            self.pos += 1;
        }
        let mut saw_digit = false;
        let mut saw_dot = false;
        while self.pos < self.bytes.len() {
            match self.bytes[self.pos] {
                b'0'..=b'9' => {
                    saw_digit = true;
                    self.pos += 1;
                }
                b'.' if !saw_dot => {
                    saw_dot = true;
                    self.pos += 1;
                }
                _ => break,
            }
        }
        if !saw_digit {
            return None;
        }
        std::str::from_utf8(&self.bytes[start..self.pos])
            .ok()?
            .parse::<f32>()
            .ok()
            .filter(|value| value.is_finite())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rejects_missing_logo_identifier_and_empty_paths() {
        assert_eq!(
            extract_logo_path("<svg><path id=\"other\" d=\"M0 0 L10 10 Z\"/></svg>"),
            Err(LogoError::MissingLogoPath)
        );
        assert_eq!(
            extract_logo_path("<svg><path id=\"logo\" d=\"   \"/></svg>"),
            Err(LogoError::EmptyPath)
        );
        assert_eq!(rasterize_path("", 64), Err(LogoError::EmptyPath));
        assert_eq!(rasterize_path("   ", 64), Err(LogoError::EmptyPath));
    }

    #[test]
    fn rejects_malformed_and_unsupported_commands_instead_of_partial_geometry() {
        assert_eq!(rasterize_path("10 20", 64), Err(LogoError::MalformedPath));
        assert_eq!(rasterize_path("M10", 64), Err(LogoError::MalformedPath));
        assert_eq!(rasterize_path("M0 0 L10", 64), Err(LogoError::MalformedPath));
        assert_eq!(rasterize_path("M0 0 Q10 10 20", 64), Err(LogoError::MalformedPath));
        assert_eq!(rasterize_path("M0 0 L20 20 Z 99", 64), Err(LogoError::MalformedPath));
        assert_eq!(
            rasterize_path("M0 0 L10 0 L10 10 Z C1 2 3 4 5 6", 64),
            Err(LogoError::UnsupportedCommand('C'))
        );
        assert_eq!(
            rasterize_path("M0 0 l10 10 z", 64),
            Err(LogoError::UnsupportedCommand('l'))
        );
        assert_eq!(
            rasterize_path("M0 0 H50 V50 Z", 64),
            Err(LogoError::UnsupportedCommand('H'))
        );
    }

    #[test]
    fn rejects_degenerate_zero_area_paths() {
        assert_eq!(rasterize_path("M10 10 L80 10 Z", 64), Err(LogoError::EmptyMask));
        assert_eq!(rasterize_path("M10 10 L50 50 L10 50 Z", 0), Err(LogoError::EmptyMask));
    }
}
