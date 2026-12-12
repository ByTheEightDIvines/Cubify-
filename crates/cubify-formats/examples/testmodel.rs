use cubify_formats::{bmd, bmdw, skeleton};

fn tube(m: &mut bmdw::BuildMesh, a: [f32; 3], b: [f32; 3], r: f32, seg: usize, rings: usize, uv: [f32; 4]) {
    let d = [b[0] - a[0], b[1] - a[1], b[2] - a[2]];
    let l = (d[0] * d[0] + d[1] * d[1] + d[2] * d[2]).sqrt();
    let ax = [d[0] / l, d[1] / l, d[2] / l];
    let up = if ax[1].abs() < 0.9 { [0.0, 1.0, 0.0] } else { [0.0, 0.0, 1.0] };
    let cross = |p: [f32; 3], q: [f32; 3]| [p[1] * q[2] - p[2] * q[1], p[2] * q[0] - p[0] * q[2], p[0] * q[1] - p[1] * q[0]];
    let norm = |p: [f32; 3]| {
        let k = (p[0] * p[0] + p[1] * p[1] + p[2] * p[2]).sqrt();
        [p[0] / k, p[1] / k, p[2] / k]
    };
    let u = norm(cross(ax, up));
    let v = cross(u, ax);
    let base = m.positions.len() as u32;
    for ri in 0..=rings {
        let t = ri as f32 / rings as f32;
        let c = [a[0] + d[0] * t, a[1] + d[1] * t, a[2] + d[2] * t];
        for si in 0..=seg {
            let ang = si as f32 / seg as f32 * std::f32::consts::TAU;
            let n = [u[0] * ang.cos() + v[0] * ang.sin(), u[1] * ang.cos() + v[1] * ang.sin(), u[2] * ang.cos() + v[2] * ang.sin()];
            m.positions.push([c[0] + n[0] * r, c[1] + n[1] * r, c[2] + n[2] * r]);
            m.normals.push(n);
            m.colors.push([255, 255, 255, 255]);
            m.uvs.push([uv[0] + (uv[2] - uv[0]) * si as f32 / seg as f32, uv[1] + (uv[3] - uv[1]) * t]);
        }
    }
    let w = (seg + 1) as u32;
    for ri in 0..rings as u32 {
        for si in 0..seg as u32 {
            let (p0, p1, p2, p3) = (base + ri * w + si, base + ri * w + si + 1, base + (ri + 1) * w + si + 1, base + (ri + 1) * w + si);
            m.tris.push([p0, p2, p1]);
            m.tris.push([p0, p3, p2]);
        }
    }
    for (end, c, sign) in [(0u32, a, -1.0f32), (rings as u32, b, 1.0)] {
        let ci = m.positions.len() as u32;
        m.positions.push(c);
        m.normals.push([ax[0] * sign, ax[1] * sign, ax[2] * sign]);
        m.colors.push([255; 4]);
        m.uvs.push([(uv[0] + uv[2]) / 2.0, if sign < 0.0 { uv[1] } else { uv[3] }]);
        for si in 0..seg as u32 {
            let (p, q) = (base + end * w + si, base + end * w + si + 1);
            if sign < 0.0 {
                m.tris.push([ci, p, q]);
            } else {
                m.tris.push([ci, q, p]);
            }
        }
    }
}

fn main() {
    let out = std::env::args().nth(1).unwrap_or_else(|| "test.bmd".into());
    let (tw, th) = (128u32, 128u32);
    let mut rgba = Vec::with_capacity((tw * th * 4) as usize);
    for y in 0..th {
        for x in 0..tw {
            let q = (x / 64) + 2 * (y / 64);
            let base = [[90, 140, 220], [230, 190, 90], [120, 200, 120], [210, 110, 160]][q as usize];
            let grid = x % 16 == 0 || y % 16 == 0;
            let k = 0.7 + 0.3 * ((x % 64) as f32 / 63.0);
            let c: [u8; 3] = if grid { [40, 40, 50] } else { base.map(|v: i32| (v as f32 * k) as u8) };
            rgba.extend_from_slice(&[c[0], c[1], c[2], 255]);
        }
    }
    let mut mesh = bmdw::BuildMesh::default();
    tube(&mut mesh, [0.0, 40.0, 0.0], [0.0, 75.0, 0.0], 12.0, 16, 8, [0.0, 0.0, 0.5, 0.5]);
    tube(&mut mesh, [0.0, 78.0, 0.0], [0.0, 98.0, 0.0], 9.0, 16, 6, [0.5, 0.0, 1.0, 0.5]);
    tube(&mut mesh, [12.0, 70.0, 0.0], [45.0, 70.0, 0.0], 4.0, 10, 10, [0.0, 0.5, 0.5, 1.0]);
    tube(&mut mesh, [-12.0, 70.0, 0.0], [-45.0, 70.0, 0.0], 4.0, 10, 10, [0.0, 0.5, 0.5, 1.0]);
    tube(&mut mesh, [6.0, 40.0, 0.0], [6.0, 2.0, 0.0], 5.0, 10, 10, [0.5, 0.5, 1.0, 1.0]);
    tube(&mut mesh, [-6.0, 40.0, 0.0], [-6.0, 2.0, 0.0], 5.0, 10, 10, [0.5, 0.5, 1.0, 1.0]);
    let model = bmdw::BuildModel {
        meshes: vec![mesh],
        materials: vec![bmdw::BuildMaterial { name: "figure".into(), texture: Some(0), cull: 2, alpha: bmdw::AlphaMode::Opaque }],
        textures: vec![bmdw::BuildTexture { name: "figure_tex".into(), width: tw as u16, height: th as u16, rgba, wrap: 1 }],
    };
    let d = bmdw::write(&model).expect("build");
    let b = bmd::read(&d, "test").expect("read");
    let j = |n: &str, p: Option<usize>, t: [f32; 3]| (n.to_string(), p, t);
    let joints = vec![
        j("center", None, [0.0, 40.0, 0.0]),
        j("spine", Some(0), [0.0, 18.0, 0.0]),
        j("head", Some(1), [0.0, 20.0, 0.0]),
        j("armL1", Some(1), [12.0, 12.0, 0.0]),
        j("armL2", Some(3), [17.0, 0.0, 0.0]),
        j("armR1", Some(1), [-12.0, 12.0, 0.0]),
        j("armR2", Some(5), [-17.0, 0.0, 0.0]),
        j("legL1", Some(0), [6.0, 0.0, 0.0]),
        j("legL2", Some(7), [0.0, -20.0, 0.0]),
        j("legR1", Some(0), [-6.0, 0.0, 0.0]),
        j("legR2", Some(9), [0.0, -20.0, 0.0]),
    ];
    let h = skeleton::new_skeleton(&d, &b, &joints).expect("skeleton");
    let hb = bmd::read(&h, "test").expect("read 2");
    let mut e = cubify_formats::bmdedit::EditModel::from_bmd(&b).expect("edit");
    for s in &mut e.shapes {
        for v in &mut s.verts {
            v.skin = cubify_formats::bmdedit::Skin::Rigid(0);
        }
    }
    let fin = cubify_formats::bmdedit::write(&h, &hb, &e).expect("write");
    let fb = bmd::read(&fin, "test").expect("read 3");
    std::fs::write(&out, &fin).expect("save");
    let tris: usize = fb.shapes.iter().map(|s| s.tris.len()).sum();
    println!("{out}: {} bytes, {} joints, {tris} triangles, {} textures", fin.len(), fb.joints.len(), fb.textures.len());
}
