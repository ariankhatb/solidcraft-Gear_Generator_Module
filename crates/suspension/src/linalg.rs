//! Dense linear algebra for the small systems the solver builds (6 unknowns): Gaussian
//! elimination with partial pivoting and the cyclic Jacobi eigenvalue method for symmetric
//! matrices.

/// Solves `a x = b` for a square `a` (rows of equal length `n`). `None` when `a` is singular
/// (a pivot below `1e-14` times the largest entry) or the sizes don't match.
pub fn solve(a: &[Vec<f64>], b: &[f64]) -> Option<Vec<f64>> {
    let n = b.len();
    if n == 0 || a.len() != n || a.iter().any(|r| r.len() != n) {
        return None;
    }
    let mut m: Vec<Vec<f64>> = a.iter().zip(b).map(|(r, bi)| r.iter().copied().chain(std::iter::once(*bi)).collect()).collect();
    let big = a.iter().flatten().fold(0.0f64, |acc, v| acc.max(v.abs()));
    if !(big > 0.0) || !big.is_finite() {
        return None;
    }
    for col in 0..n {
        let piv = (col..n).max_by(|&i, &j| m[i][col].abs().total_cmp(&m[j][col].abs()))?;
        if m[piv][col].abs() <= 1e-14 * big {
            return None;
        }
        m.swap(col, piv);
        let (top, rest) = m.split_at_mut(col + 1);
        let pivot_row = top.last()?;
        for row in rest.iter_mut() {
            let f = row[col] / pivot_row[col];
            if f != 0.0 {
                for (x, p) in row.iter_mut().zip(pivot_row.iter()).skip(col) {
                    *x -= f * p;
                }
            }
        }
    }
    let mut x = vec![0.0; n];
    for r in (0..n).rev() {
        let s: f64 = (r + 1..n).map(|c| m[r][c] * x[c]).sum();
        x[r] = (m[r][n] - s) / m[r][r];
    }
    x.iter().all(|v| v.is_finite()).then_some(x)
}

/// `jᵀ j` (n × n) for `j` with rows of length `n`.
pub fn normal(j: &[Vec<f64>], n: usize) -> Vec<Vec<f64>> {
    let mut a = vec![vec![0.0; n]; n];
    for row in j {
        for p in 0..n.min(row.len()) {
            for q in 0..n.min(row.len()) {
                a[p][q] += row[p] * row[q];
            }
        }
    }
    a
}

/// The eigenvalues and eigenvectors (as columns: `vecs[i][k]` is entry `i` of vector `k`) of a
/// symmetric matrix, eigenvalues ascending with their vectors.
pub fn sym_eigen(a: &[Vec<f64>]) -> (Vec<f64>, Vec<Vec<f64>>) {
    let n = a.len();
    let mut m: Vec<Vec<f64>> = a.to_vec();
    let mut v = vec![vec![0.0; n]; n];
    for (i, row) in v.iter_mut().enumerate() {
        row[i] = 1.0;
    }
    for _sweep in 0..100 {
        let off: f64 = (0..n).flat_map(|p| (0..n).filter(move |&q| q != p).map(move |q| (p, q))).map(|(p, q)| m[p][q] * m[p][q]).sum();
        let diag: f64 = (0..n).map(|p| m[p][p] * m[p][p]).sum();
        if off <= 1e-30 * diag.max(1e-300) {
            break;
        }
        for p in 0..n {
            for q in p + 1..n {
                if m[p][q].abs() < 1e-300 {
                    continue;
                }
                let theta = (m[q][q] - m[p][p]) / (2.0 * m[p][q]);
                let t = theta.signum() / (theta.abs() + (theta * theta + 1.0).sqrt());
                let t = if theta == 0.0 { 1.0 } else { t };
                let c = 1.0 / (t * t + 1.0).sqrt();
                let s = t * c;
                for row in m.iter_mut() {
                    let (mkp, mkq) = (row[p], row[q]);
                    row[p] = c * mkp - s * mkq;
                    row[q] = s * mkp + c * mkq;
                }
                let (rp, rq) = (m[p].clone(), m[q].clone());
                for (k, (a, b)) in rp.iter().zip(&rq).enumerate() {
                    m[p][k] = c * a - s * b;
                    m[q][k] = s * a + c * b;
                }
                for row in v.iter_mut() {
                    let (vp, vq) = (row[p], row[q]);
                    row[p] = c * vp - s * vq;
                    row[q] = s * vp + c * vq;
                }
            }
        }
    }
    let mut order: Vec<usize> = (0..n).collect();
    order.sort_by(|&i, &j| m[i][i].total_cmp(&m[j][j]));
    let vals = order.iter().map(|&i| m[i][i]).collect();
    let vecs = (0..n).map(|r| order.iter().map(|&k| v[r][k]).collect()).collect();
    (vals, vecs)
}

/// The singular values of `j` (rows of length `n`), ascending.
pub fn singular_values(j: &[Vec<f64>], n: usize) -> Vec<f64> {
    sym_eigen(&normal(j, n)).0.into_iter().map(|l| l.max(0.0).sqrt()).collect()
}
