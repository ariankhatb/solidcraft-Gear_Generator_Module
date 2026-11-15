//! Small 3D vector and rotation helpers (plain `[f64; 3]` and `[[f64; 3]; 3]`).

pub type V3 = [f64; 3];
/// A rotation matrix, rows first.
pub type M3 = [[f64; 3]; 3];

pub const X: V3 = [1.0, 0.0, 0.0];
pub const Y: V3 = [0.0, 1.0, 0.0];
pub const Z: V3 = [0.0, 0.0, 1.0];
pub const IDENTITY: M3 = [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]];

pub fn add(a: V3, b: V3) -> V3 {
    [a[0] + b[0], a[1] + b[1], a[2] + b[2]]
}
pub fn sub(a: V3, b: V3) -> V3 {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}
pub fn scale(a: V3, k: f64) -> V3 {
    [a[0] * k, a[1] * k, a[2] * k]
}
pub fn dot(a: V3, b: V3) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}
pub fn cross(a: V3, b: V3) -> V3 {
    [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]]
}
pub fn norm(a: V3) -> f64 {
    dot(a, a).sqrt()
}
pub fn dist(a: V3, b: V3) -> f64 {
    norm(sub(a, b))
}
/// `a` scaled to length 1, or `None` for a (nearly) zero or non-finite vector.
pub fn unit(a: V3) -> Option<V3> {
    let n = norm(a);
    if n > 1e-300 && n.is_finite() { Some(scale(a, 1.0 / n)) } else { None }
}
/// `a + t (b - a)`.
pub fn lerp(a: V3, b: V3, t: f64) -> V3 {
    add(a, scale(sub(b, a), t))
}
pub fn finite(a: V3) -> bool {
    a.iter().all(|c| c.is_finite())
}
/// The angle between two directions, in radians (0..π); 0 when either is zero.
pub fn angle(a: V3, b: V3) -> f64 {
    // atan2 of |a×b| and a·b keeps full precision near 0 and π.
    let c = norm(cross(a, b));
    let d = dot(a, b);
    if c == 0.0 && d == 0.0 { 0.0 } else { c.atan2(d) }
}

pub fn mul(m: &M3, v: V3) -> V3 {
    [dot(m[0], v), dot(m[1], v), dot(m[2], v)]
}
/// `mᵀ v`.
pub fn mul_t(m: &M3, v: V3) -> V3 {
    [
        m[0][0] * v[0] + m[1][0] * v[1] + m[2][0] * v[2],
        m[0][1] * v[0] + m[1][1] * v[1] + m[2][1] * v[2],
        m[0][2] * v[0] + m[1][2] * v[1] + m[2][2] * v[2],
    ]
}
pub fn matmul(a: &M3, b: &M3) -> M3 {
    let mut r = [[0.0; 3]; 3];
    for (i, row) in r.iter_mut().enumerate() {
        for (j, c) in row.iter_mut().enumerate() {
            *c = a[i][0] * b[0][j] + a[i][1] * b[1][j] + a[i][2] * b[2][j];
        }
    }
    r
}
/// The rotation by the rotation vector `w` (axis × angle in radians): Rodrigues' formula.
pub fn rotation(w: V3) -> M3 {
    let th = norm(w);
    if th < 1e-300 {
        return IDENTITY;
    }
    let k = scale(w, 1.0 / th);
    let (s, c) = th.sin_cos();
    let v = 1.0 - c;
    [
        [c + k[0] * k[0] * v, k[0] * k[1] * v - k[2] * s, k[0] * k[2] * v + k[1] * s],
        [k[1] * k[0] * v + k[2] * s, c + k[1] * k[1] * v, k[1] * k[2] * v - k[0] * s],
        [k[2] * k[0] * v - k[1] * s, k[2] * k[1] * v + k[0] * s, c + k[2] * k[2] * v],
    ]
}
/// Rotates `a` towards `b` by the fraction `t` of the angle between them (spherical
/// interpolation of unit vectors); `a` when they are (anti)parallel.
pub fn slerp(a: V3, b: V3, t: f64) -> V3 {
    let ax = cross(a, b);
    match unit(ax) {
        Some(k) => mul(&rotation(scale(k, angle(a, b) * t)), a),
        None => a,
    }
}
