use std::f64::consts::PI;

/// A parsed SVG path segment. After `normalize`, only `M`, `L`, `C`, `Z` remain.
#[derive(Clone, Debug, PartialEq)]
pub struct Segment {
    pub key: char,
    pub data: Vec<f64>,
}

fn param_count(cmd: char) -> Option<usize> {
    match cmd {
        'A' | 'a' => Some(7),
        'C' | 'c' => Some(6),
        'H' | 'h' | 'V' | 'v' => Some(1),
        'L' | 'l' | 'M' | 'm' | 'T' | 't' => Some(2),
        'Q' | 'q' | 'S' | 's' => Some(4),
        'Z' | 'z' => Some(0),
        _ => None,
    }
}

#[derive(Clone, Debug)]
enum Token {
    Command(char),
    Number(f64),
    Eod,
}

fn tokenize(d: &str) -> Vec<Token> {
    let bytes = d.as_bytes();
    let mut i = 0;
    let mut tokens = Vec::new();
    while i < bytes.len() {
        let c = bytes[i];
        if matches!(c, b' ' | b'\t' | b'\r' | b'\n' | b',') {
            i += 1;
            continue;
        }
        if param_count(c as char).is_some() {
            tokens.push(Token::Command(c as char));
            i += 1;
            continue;
        }
        // Parse float matching JS: /^(([-+]?[0-9]+(\.[0-9]*)?|[-+]?\.[0-9]+)([eE][-+]?[0-9]+)?)/
        let start = i;
        if bytes[i] == b'+' || bytes[i] == b'-' {
            i += 1;
        }
        let mut has_digits = false;
        while i < bytes.len() && bytes[i].is_ascii_digit() {
            has_digits = true;
            i += 1;
        }
        if i < bytes.len() && bytes[i] == b'.' {
            i += 1;
            while i < bytes.len() && bytes[i].is_ascii_digit() {
                has_digits = true;
                i += 1;
            }
        }
        if !has_digits {
            return Vec::new();
        }
        if i < bytes.len() && (bytes[i] == b'e' || bytes[i] == b'E') {
            let exp_save = i;
            i += 1;
            if i < bytes.len() && (bytes[i] == b'+' || bytes[i] == b'-') {
                i += 1;
            }
            let mut exp_digits = false;
            while i < bytes.len() && bytes[i].is_ascii_digit() {
                exp_digits = true;
                i += 1;
            }
            if !exp_digits {
                i = exp_save;
            }
        }
        let Ok(s) = std::str::from_utf8(&bytes[start..i]) else {
            return Vec::new();
        };
        let Ok(v) = s.parse::<f64>() else {
            return Vec::new();
        };
        tokens.push(Token::Number(v));
    }
    tokens.push(Token::Eod);
    tokens
}

/// Port of `path-data-parser`'s `parsePath`.
pub fn parse_path(d: &str) -> Vec<Segment> {
    let tokens = tokenize(d);
    if tokens.is_empty() {
        return Vec::new();
    }
    let mut segments = Vec::new();
    let mut mode: Option<char> = None;
    let mut index = 0usize;
    loop {
        match tokens.get(index) {
            None | Some(Token::Eod) => break,
            Some(tok) => {
                let params_count;
                if mode.is_none() {
                    if let Token::Command(c @ ('M' | 'm')) = *tok {
                        index += 1;
                        let Some(n) = param_count(c) else {
                            break;
                        };
                        params_count = n;
                        mode = Some(c);
                    } else {
                        let mut prefixed = String::from("M0,0");
                        prefixed.push_str(d);
                        return parse_path(&prefixed);
                    }
                } else if matches!(tok, Token::Number(_)) {
                    let Some(n) = mode.and_then(param_count) else {
                        break;
                    };
                    params_count = n;
                } else if let Token::Command(c) = *tok {
                    index += 1;
                    params_count = match param_count(c) {
                        Some(n) => n,
                        None => return segments,
                    };
                    mode = Some(c);
                } else {
                    break;
                }
                if index + params_count >= tokens.len() {
                    break;
                }
                let mut params = Vec::with_capacity(params_count);
                for tok_item in tokens.iter().skip(index).take(params_count) {
                    match *tok_item {
                        Token::Number(v) => params.push(v),
                        _ => return segments,
                    }
                }
                let Some(current_mode) = mode else {
                    break;
                };
                segments.push(Segment {
                    key: current_mode,
                    data: params,
                });
                index += params_count;
                if current_mode == 'M' {
                    mode = Some('L');
                } else if current_mode == 'm' {
                    mode = Some('l');
                }
            }
        }
    }
    segments
}

/// Port of `path-data-parser`'s `absolutize`.
pub fn absolutize(segments: &[Segment]) -> Vec<Segment> {
    let mut cx = 0.0;
    let mut cy = 0.0;
    let mut subx = 0.0;
    let mut suby = 0.0;
    let mut out = Vec::with_capacity(segments.len());
    for seg in segments {
        let d = seg.data.as_slice();
        match (seg.key, d) {
            ('M', &[x, y, ..]) => {
                out.push(Segment {
                    key: 'M',
                    data: d.to_vec(),
                });
                cx = x;
                cy = y;
                subx = cx;
                suby = cy;
            }
            ('m', &[dx, dy, ..]) => {
                cx += dx;
                cy += dy;
                out.push(Segment {
                    key: 'M',
                    data: vec![cx, cy],
                });
                subx = cx;
                suby = cy;
            }
            ('L', &[x, y, ..]) => {
                out.push(Segment {
                    key: 'L',
                    data: d.to_vec(),
                });
                cx = x;
                cy = y;
            }
            ('l', &[dx, dy, ..]) => {
                cx += dx;
                cy += dy;
                out.push(Segment {
                    key: 'L',
                    data: vec![cx, cy],
                });
            }
            ('C', &[_, _, _, _, x, y, ..]) => {
                out.push(Segment {
                    key: 'C',
                    data: d.to_vec(),
                });
                cx = x;
                cy = y;
            }
            ('c', d) if d.len() >= 6 => {
                let newdata: Vec<f64> = d
                    .iter()
                    .enumerate()
                    .map(|(i, v)| if i % 2 == 1 { v + cy } else { v + cx })
                    .collect();
                if let [_, _, _, _, nx, ny, ..] = newdata.as_slice() {
                    cx = *nx;
                    cy = *ny;
                }
                out.push(Segment {
                    key: 'C',
                    data: newdata,
                });
            }
            ('Q', &[_, _, x, y, ..]) => {
                out.push(Segment {
                    key: 'Q',
                    data: d.to_vec(),
                });
                cx = x;
                cy = y;
            }
            ('q', d) if d.len() >= 4 => {
                let newdata: Vec<f64> = d
                    .iter()
                    .enumerate()
                    .map(|(i, v)| if i % 2 == 1 { v + cy } else { v + cx })
                    .collect();
                if let [_, _, nx, ny, ..] = newdata.as_slice() {
                    cx = *nx;
                    cy = *ny;
                }
                out.push(Segment {
                    key: 'Q',
                    data: newdata,
                });
            }
            ('A', &[_, _, _, _, _, x, y, ..]) => {
                out.push(Segment {
                    key: 'A',
                    data: d.to_vec(),
                });
                cx = x;
                cy = y;
            }
            ('a', &[rx, ry, rot, large, sweep, dx, dy, ..]) => {
                cx += dx;
                cy += dy;
                out.push(Segment {
                    key: 'A',
                    data: vec![rx, ry, rot, large, sweep, cx, cy],
                });
            }
            ('H', &[x, ..]) => {
                out.push(Segment {
                    key: 'H',
                    data: d.to_vec(),
                });
                cx = x;
            }
            ('h', &[dx, ..]) => {
                cx += dx;
                out.push(Segment {
                    key: 'H',
                    data: vec![cx],
                });
            }
            ('V', &[y, ..]) => {
                out.push(Segment {
                    key: 'V',
                    data: d.to_vec(),
                });
                cy = y;
            }
            ('v', &[dy, ..]) => {
                cy += dy;
                out.push(Segment {
                    key: 'V',
                    data: vec![cy],
                });
            }
            ('S', &[_, _, x, y, ..]) => {
                out.push(Segment {
                    key: 'S',
                    data: d.to_vec(),
                });
                cx = x;
                cy = y;
            }
            ('s', d) if d.len() >= 4 => {
                let newdata: Vec<f64> = d
                    .iter()
                    .enumerate()
                    .map(|(i, v)| if i % 2 == 1 { v + cy } else { v + cx })
                    .collect();
                if let [_, _, nx, ny, ..] = newdata.as_slice() {
                    cx = *nx;
                    cy = *ny;
                }
                out.push(Segment {
                    key: 'S',
                    data: newdata,
                });
            }
            ('T', &[x, y, ..]) => {
                out.push(Segment {
                    key: 'T',
                    data: d.to_vec(),
                });
                cx = x;
                cy = y;
            }
            ('t', &[dx, dy, ..]) => {
                cx += dx;
                cy += dy;
                out.push(Segment {
                    key: 'T',
                    data: vec![cx, cy],
                });
            }
            ('Z' | 'z', _) => {
                out.push(Segment {
                    key: 'Z',
                    data: Vec::new(),
                });
                cx = subx;
                cy = suby;
            }
            _ => {}
        }
    }
    out
}

/// Port of `path-data-parser`'s `normalize` (output contains only M, L, C, Z).
pub fn normalize(segments: &[Segment]) -> Vec<Segment> {
    let mut out = Vec::with_capacity(segments.len());
    let mut last_type = '\0';
    let mut cx = 0.0;
    let mut cy = 0.0;
    let mut subx = 0.0;
    let mut suby = 0.0;
    let mut lcx = 0.0;
    let mut lcy = 0.0;
    for seg in segments {
        let d = seg.data.as_slice();
        let mut applied = true;
        match (seg.key, d) {
            ('M', &[x, y, ..]) => {
                out.push(Segment {
                    key: 'M',
                    data: d.to_vec(),
                });
                cx = x;
                cy = y;
                subx = cx;
                suby = cy;
            }
            ('C', &[_, _, lx, ly, x, y, ..]) => {
                out.push(Segment {
                    key: 'C',
                    data: d.to_vec(),
                });
                cx = x;
                cy = y;
                lcx = lx;
                lcy = ly;
            }
            ('L', &[x, y, ..]) => {
                out.push(Segment {
                    key: 'L',
                    data: d.to_vec(),
                });
                cx = x;
                cy = y;
            }
            ('H', &[x, ..]) => {
                cx = x;
                out.push(Segment {
                    key: 'L',
                    data: vec![cx, cy],
                });
            }
            ('V', &[y, ..]) => {
                cy = y;
                out.push(Segment {
                    key: 'L',
                    data: vec![cx, cy],
                });
            }
            ('S', &[x2, y2, x, y, ..]) => {
                let (cx1, cy1) = if last_type == 'C' || last_type == 'S' {
                    (cx + (cx - lcx), cy + (cy - lcy))
                } else {
                    (cx, cy)
                };
                out.push(Segment {
                    key: 'C',
                    data: vec![cx1, cy1, x2, y2, x, y],
                });
                lcx = x2;
                lcy = y2;
                cx = x;
                cy = y;
            }
            ('T', &[x, y, ..]) => {
                let (x1, y1) = if last_type == 'Q' || last_type == 'T' {
                    (cx + (cx - lcx), cy + (cy - lcy))
                } else {
                    (cx, cy)
                };
                let cx1 = cx + 2.0 * (x1 - cx) / 3.0;
                let cy1 = cy + 2.0 * (y1 - cy) / 3.0;
                let cx2 = x + 2.0 * (x1 - x) / 3.0;
                let cy2 = y + 2.0 * (y1 - y) / 3.0;
                out.push(Segment {
                    key: 'C',
                    data: vec![cx1, cy1, cx2, cy2, x, y],
                });
                lcx = x1;
                lcy = y1;
                cx = x;
                cy = y;
            }
            ('Q', &[x1, y1, x, y, ..]) => {
                let cx1 = cx + 2.0 * (x1 - cx) / 3.0;
                let cy1 = cy + 2.0 * (y1 - cy) / 3.0;
                let cx2 = x + 2.0 * (x1 - x) / 3.0;
                let cy2 = y + 2.0 * (y1 - y) / 3.0;
                out.push(Segment {
                    key: 'C',
                    data: vec![cx1, cy1, cx2, cy2, x, y],
                });
                lcx = x1;
                lcy = y1;
                cx = x;
                cy = y;
            }
            ('A', &[raw_r1, raw_r2, angle, large_val, sweep_val, x, y, ..]) => {
                let r1 = raw_r1.abs();
                let r2 = raw_r2.abs();
                let large_arc = large_val != 0.0;
                let sweep = sweep_val != 0.0;
                if r1 == 0.0 || r2 == 0.0 {
                    out.push(Segment {
                        key: 'C',
                        data: vec![cx, cy, x, y, x, y],
                    });
                    cx = x;
                    cy = y;
                } else if cx != x || cy != y {
                    let curves =
                        arc_to_cubic_curves(cx, cy, x, y, r1, r2, angle, large_arc, sweep, None);
                    for c in curves {
                        out.push(Segment {
                            key: 'C',
                            data: c.to_vec(),
                        });
                    }
                    cx = x;
                    cy = y;
                }
            }
            ('Z', _) => {
                out.push(Segment {
                    key: 'Z',
                    data: Vec::new(),
                });
                cx = subx;
                cy = suby;
            }
            _ => {
                applied = false;
            }
        }
        if applied {
            last_type = seg.key;
        }
    }
    out
}

fn rotate(x: f64, y: f64, angle_rad: f64) -> (f64, f64) {
    let (sin, cos) = angle_rad.sin_cos();
    (x * cos - y * sin, x * sin + y * cos)
}

#[allow(clippy::too_many_arguments)]
fn arc_to_cubic_curves(
    mut x1: f64,
    mut y1: f64,
    mut x2: f64,
    mut y2: f64,
    mut r1: f64,
    mut r2: f64,
    angle: f64,
    large_arc_flag: bool,
    sweep_flag: bool,
    recursive: Option<(f64, f64, f64, f64)>,
) -> Vec<[f64; 6]> {
    let angle_rad = (PI * angle) / 180.0;
    let mut params: Vec<[f64; 2]> = Vec::new();
    let (mut f1, mut f2, cx, cy);
    if let Some((rf1, rf2, rcx, rcy)) = recursive {
        f1 = rf1;
        f2 = rf2;
        cx = rcx;
        cy = rcy;
    } else {
        (x1, y1) = rotate(x1, y1, -angle_rad);
        (x2, y2) = rotate(x2, y2, -angle_rad);
        let x = (x1 - x2) / 2.0;
        let y = (y1 - y2) / 2.0;
        let mut h = (x * x) / (r1 * r1) + (y * y) / (r2 * r2);
        if h > 1.0 {
            h = h.sqrt();
            r1 *= h;
            r2 *= h;
        }
        let sign = if large_arc_flag == sweep_flag {
            -1.0
        } else {
            1.0
        };
        let r1_pow = r1 * r1;
        let r2_pow = r2 * r2;
        let left = r1_pow * r2_pow - r1_pow * y * y - r2_pow * x * x;
        let right = r1_pow * y * y + r2_pow * x * x;
        let k = sign * (left / right).abs().sqrt();
        cx = k * r1 * y / r2 + (x1 + x2) / 2.0;
        cy = k * -r2 * x / r1 + (y1 + y2) / 2.0;
        let round9 = |v: f64| ((v * 1e9).round() / 1e9).clamp(-1.0, 1.0);
        f1 = round9((y1 - cy) / r2).asin();
        f2 = round9((y2 - cy) / r2).asin();
        if x1 < cx {
            f1 = PI - f1;
        }
        if x2 < cx {
            f2 = PI - f2;
        }
        if f1 < 0.0 {
            f1 += PI * 2.0;
        }
        if f2 < 0.0 {
            f2 += PI * 2.0;
        }
        if sweep_flag && f1 > f2 {
            f1 -= PI * 2.0;
        }
        if !sweep_flag && f2 > f1 {
            f2 -= PI * 2.0;
        }
    }
    let mut df = f2 - f1;
    let max_delta = PI * 120.0 / 180.0;
    if df.abs() > max_delta {
        let f2old = f2;
        let x2old = x2;
        let y2old = y2;
        if sweep_flag && f2 > f1 {
            f2 = f1 + max_delta;
        } else {
            f2 = f1 - max_delta;
        }
        x2 = cx + r1 * f2.cos();
        y2 = cy + r2 * f2.sin();
        let rec_curves = arc_to_cubic_curves(
            x2,
            y2,
            x2old,
            y2old,
            r1,
            r2,
            angle,
            false,
            sweep_flag,
            Some((f2, f2old, cx, cy)),
        );
        for c in rec_curves {
            params.push([c[0], c[1]]);
            params.push([c[2], c[3]]);
            params.push([c[4], c[5]]);
        }
    }
    df = f2 - f1;
    let c1 = f1.cos();
    let s1 = f1.sin();
    let c2 = f2.cos();
    let s2 = f2.sin();
    let t = (df / 4.0).tan();
    let hx = 4.0 / 3.0 * r1 * t;
    let hy = 4.0 / 3.0 * r2 * t;
    let m1 = [x1, y1];
    let mut m2 = [x1 + hx * s1, y1 - hy * c1];
    let m3 = [x2 + hx * s2, y2 - hy * c2];
    let m4 = [x2, y2];
    m2[0] = 2.0 * m1[0] - m2[0];
    m2[1] = 2.0 * m1[1] - m2[1];
    let mut combined = vec![m2, m3, m4];
    combined.extend(params);
    if recursive.is_some() {
        combined
            .as_chunks::<3>()
            .0
            .iter()
            .map(|ch| [ch[0][0], ch[0][1], ch[1][0], ch[1][1], ch[2][0], ch[2][1]])
            .collect()
    } else {
        let mut curves = Vec::with_capacity(combined.len() / 3);
        for ch in combined.as_chunks::<3>().0 {
            let r1 = rotate(ch[0][0], ch[0][1], angle_rad);
            let r2 = rotate(ch[1][0], ch[1][1], angle_rad);
            let r3 = rotate(ch[2][0], ch[2][1], angle_rad);
            curves.push([r1.0, r1.1, r2.0, r2.1, r3.0, r3.1]);
        }
        curves
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn absolutize_and_normalize_ignore_truncated_segments_without_panicking() {
        let malformed = vec![
            Segment {
                key: 'M',
                data: vec![10.0],
            },
            Segment {
                key: 'C',
                data: vec![1.0, 2.0],
            },
            Segment {
                key: 'A',
                data: vec![5.0, 5.0, 0.0],
            },
            Segment {
                key: 'S',
                data: vec![],
            },
            Segment {
                key: 'Q',
                data: vec![1.0],
            },
            Segment {
                key: 'T',
                data: vec![],
            },
            Segment {
                key: 'H',
                data: vec![],
            },
            Segment {
                key: 'V',
                data: vec![],
            },
        ];
        assert!(absolutize(&malformed).is_empty());
        assert!(normalize(&malformed).is_empty());
    }
}
