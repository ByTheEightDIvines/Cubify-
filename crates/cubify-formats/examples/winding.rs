fn main() {
    for p in std::env::args().skip(1) {
        let d = std::fs::read(&p).unwrap();
        let b = cubify_formats::bmd::read(&d, &p).unwrap();
        let (mut ccw, mut cw) = (0, 0);
        for part in b.build_geometry() {
            if part.normals.len() != part.positions.len() { continue; }
            for t in 0..part.positions.len() / 3 {
                let [a, bb, c] = [part.positions[3 * t], part.positions[3 * t + 1], part.positions[3 * t + 2]];
                let u = [bb[0] - a[0], bb[1] - a[1], bb[2] - a[2]];
                let v = [c[0] - a[0], c[1] - a[1], c[2] - a[2]];
                let n = [u[1] * v[2] - u[2] * v[1], u[2] * v[0] - u[0] * v[2], u[0] * v[1] - u[1] * v[0]];
                let vn = part.normals[3 * t];
                let dot = n[0] * vn[0] + n[1] * vn[1] + n[2] * vn[2];
                if dot > 0.0 { ccw += 1 } else if dot < 0.0 { cw += 1 }
            }
        }
        println!("{p}: normals agree with CCW winding {ccw}, with CW winding {cw}");
    }
}
