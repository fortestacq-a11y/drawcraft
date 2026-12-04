pub type InclusiveRange = [f64; 2];

#[inline]
pub fn range_inclusive(start: f64, end: f64) -> InclusiveRange {
    [start, end]
}

#[inline]
pub fn ranges_overlap([a0, a1]: InclusiveRange, [b0, b1]: InclusiveRange) -> bool {
    if a0 <= b0 {
        a1 >= b0
    } else {
        b1 >= a0
    }
}

#[inline]
pub fn range_intersection(
    [a0, a1]: InclusiveRange,
    [b0, b1]: InclusiveRange,
) -> Option<InclusiveRange> {
    let start = a0.max(b0);
    let end = a1.min(b1);
    if start <= end {
        Some([start, end])
    } else {
        None
    }
}

#[inline]
pub fn range_includes_value(value: f64, [min, max]: InclusiveRange) -> bool {
    value >= min && value <= max
}
