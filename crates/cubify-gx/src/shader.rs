use cubify_formats::bmd::Material;
use std::fmt::Write;

use crate::layout::WGSL_HEADER;

const KFRAC: [f32; 8] = [1.0, 7.0 / 8.0, 3.0 / 4.0, 5.0 / 8.0, 1.0 / 2.0, 3.0 / 8.0, 1.0 / 4.0, 1.0 / 8.0];

fn f(x: f32) -> String {
    let s = format!("{:.6}", x);
    if s.contains('.') { s } else { s + ".0" }
}

fn v3s(x: &str) -> String {
    format!("vec3<f32>({x})")
}

fn texgen_code(m: &Material, k: usize) -> String {
    let g = m.texgens[k];
    let src = match g.src {
        4..=11 => format!("vec4<f32>(v.uv{}, 1.0, 1.0)", g.src - 4),
        0 => "vec4<f32>(v.pos, 1.0)".to_string(),
        1 => "vec4<f32>(normalize(v.nrm), 1.0)".to_string(),
        _ => "vec4<f32>(0.0, 0.0, 1.0, 1.0)".to_string(),
    };
    let proj = g.kind == 0 && g.mtx != 60 && !(4..=11).contains(&g.src);
    if proj {
        format!("{{ let q = mat.texgen[{k}] * {src}; var qz = 1.0; if (abs(q.z) > 1e-6) {{ qz = q.z; }} o.tc{k} = q.xy / qz; }}")
    } else {
        format!("o.tc{k} = (mat.texgen[{k}] * {src}).xy;")
    }
}

fn chan_code(m: &Material, ci: usize, alpha: bool) -> String {
    let Some(ch) = m.channels[ci] else {
        return if alpha { "1.0".into() } else { "vec3<f32>(1.0)".into() };
    };
    let k = ci >> 1;
    let vtx = format!("v.c{k}");
    let src = if ch.mat_src != 0 { vtx.clone() } else { format!("mat.mat{k}") };
    let sw = if alpha { ".a" } else { ".rgb" };
    let s = format!("{src}{sw}");
    if ch.enable == 0 {
        return s;
    }
    let amb = if ch.amb_src != 0 { format!("{vtx}{sw}") } else { format!("mat.amb{k}{sw}") };
    let lit: Vec<String> = (0..8)
        .filter(|i| ch.lit_mask & (1 << i) != 0)
        .map(|i| format!("gx_light({i}u, wp, n, {}u, {}u){sw}", ch.diffuse.min(2), ch.attn.min(1)))
        .collect();
    let sum = if lit.is_empty() { if alpha { "0.0".to_string() } else { "vec3<f32>(0.0)".to_string() } } else { lit.join(" + ") };
    if alpha {
        format!("({s} * clamp({amb} + {sum}, 0.0, 1.0))")
    } else {
        format!("({s} * clamp({amb} + {sum}, vec3<f32>(0.0), vec3<f32>(1.0)))")
    }
}

fn cmp_c(op: u8, a: &str, b: &str) -> String {
    let pack = "vec3<f32>(1.0 / 65536.0, 1.0 / 256.0, 1.0)";
    match op {
        8 => format!("vec3<f32>(step(({b}).r + 0.001, ({a}).r))"),
        9 => format!("vec3<f32>(1.0 - step(0.002, abs(({a}).r - ({b}).r)))"),
        10 | 12 => format!("vec3<f32>(step(dot({b}, {pack}) + 0.00001, dot({a}, {pack})))"),
        11 | 13 => format!("vec3<f32>(1.0 - step(0.00001, abs(dot({a} - {b}, {pack}))))"),
        14 => format!("step({b} + vec3<f32>(0.001), {a})"),
        _ => format!("(vec3<f32>(1.0) - step(vec3<f32>(0.002), abs({a} - {b})))"),
    }
}

fn cmp_a(op: u8, a: &str, b: &str) -> String {
    if op == 15 || op % 2 == 1 {
        format!("(1.0 - step(0.002, abs({a} - {b})))")
    } else {
        format!("step({b} + 0.001, {a})")
    }
}

fn swizzle(t: [u8; 4]) -> String {
    t.iter().map(|&c| ['r', 'g', 'b', 'a'][(c & 3) as usize]).collect()
}

fn alpha_test(func: u8, r: f32) -> String {
    match func {
        0 => "false".into(),
        1 => format!("(a < {})", f(r)),
        2 => format!("(abs(a - {}) < 0.002)", f(r)),
        3 => format!("(a <= {} + 0.002)", f(r)),
        4 => format!("(a > {})", f(r)),
        5 => format!("(abs(a - {}) >= 0.002)", f(r)),
        6 => format!("(a >= {} - 0.002)", f(r)),
        _ => "true".into(),
    }
}

pub fn used_texmaps(m: &Material) -> Vec<usize> {
    let mut v: Vec<usize> = m.order.iter().map(|o| o.texmap as usize).filter(|&x| x < 8).collect();
    if let Some(ind) = m.indirect.as_ref().filter(|i| i.enabled != 0) {
        for &(_, map) in ind.order.iter().take(ind.stage_count as usize) {
            if (map as usize) < 8 {
                v.push(map as usize);
            }
        }
    }
    v.sort_unstable();
    v.dedup();
    v
}

pub fn material_wgsl(m: &Material, texture_names: &[String]) -> String {
    let ng = m.texgens.len().min(8);
    let mut s = String::from(WGSL_HEADER);

    s.push_str("\n@vertex\nfn vs_main(v: VsIn) -> VsOut {\n    var o: VsOut;\n");
    s.push_str("    let wp = (mat.model * vec4<f32>(v.pos, 1.0)).xyz;\n    let n = normalize((mat.model * vec4<f32>(v.nrm, 0.0)).xyz);\n");
    s.push_str("    o.clip = scene.view_proj * vec4<f32>(wp, 1.0);\n    o.wpos = wp;\n    o.vz = -(scene.view * vec4<f32>(wp, 1.0)).z;\n");
    let _ = writeln!(s, "    o.c0 = vec4<f32>({}, {});", chan_code(m, 0, false), chan_code(m, 1, true));
    let _ = writeln!(s, "    o.c1 = vec4<f32>({}, {});", chan_code(m, 2, false), chan_code(m, 3, true));
    for k in 0..8 {
        if k < ng {
            let _ = writeln!(s, "    {}", texgen_code(m, k));
        } else {
            let _ = writeln!(s, "    o.tc{k} = vec2<f32>(0.0);");
        }
    }
    s.push_str("    return o;\n}\n");

    s.push_str("\n@fragment\nfn fs_main(i: VsOut) -> @location(0) vec4<f32> {\n");
    s.push_str("    let nn_ = normalize(cross(dpdx(i.wpos), dpdy(i.wpos)));\n    let shade_ = 0.45 + 0.55 * abs(dot(nn_, normalize(scene.eye.xyz - i.wpos)));\n");
    s.push_str("    var rP = mat.tev_color[3];\n    var r0 = mat.tev_color[0];\n    var r1 = mat.tev_color[1];\n    var r2 = mat.tev_color[2];\n");
    let regs = ["rP", "r0", "r1", "r2"];
    let tc = |k: usize| format!("i.tc{}", k.min(7));
    let mut last_c = "rP";
    let mut last_a = "rP";
    let ind = m.indirect.as_ref().filter(|i| i.enabled != 0);
    for k in 0..(m.stage_count as usize).min(m.stages.len()).min(m.order.len()) {
        let o = m.order[k];
        let st = m.stages[k];
        let [ras_sw, tex_sw] = m.swap_mode.get(k).copied().unwrap_or([0, 0]);
        let sw = |ti: u8| swizzle(m.swap_table[(ti & 3) as usize]);
        let mut tex = "vec4<f32>(1.0)".to_string();
        let map = o.texmap as usize;
        if o.texmap != 255 && map < 8 && m.tex_no[map].is_some() {
            let tci = if o.texcoord == 255 { 0 } else { o.texcoord as usize };
            let mut coord = tc(tci);
            if let Some(ind) = ind {
                if let Some(it) = ind.stages.get(k) {
                    let mi = (it.mtx & 3) as usize;
                    if it.mtx != 0 && it.stage < ind.stage_count && mi >= 1 && mi <= ind.matrices.len() && (it.stage as usize) < ind.order.len() {
                        let (itc, imap) = ind.order[it.stage as usize];
                        let (scs, sct) = ind.scales.get(it.stage as usize).copied().unwrap_or((0, 0));
                        let im = &ind.matrices[mi - 1];
                        let e = 2f32.powi(im.exp as i32);
                        let bias = format!(
                            "vec3<f32>({}, {}, {})",
                            if it.bias & 1 != 0 { "-128.0" } else { "0.0" },
                            if it.bias & 2 != 0 { "-128.0" } else { "0.0" },
                            if it.bias & 4 != 0 { "-128.0" } else { "0.0" }
                        );
                        let imap = (imap as usize).min(7);
                        let _ = writeln!(
                            s,
                            "    let ind{k} = textureSample(t{imap}, s{imap}, {} / vec2<f32>({}, {})).abg * 255.0 + {bias};",
                            tc(itc as usize),
                            f(2f32.powi(scs as i32)),
                            f(2f32.powi(sct as i32))
                        );
                        let _ = writeln!(
                            s,
                            "    let off{k} = vec2<f32>(dot(vec3<f32>({}, {}, {}), ind{k}), dot(vec3<f32>({}, {}, {}), ind{k})) * {};",
                            f(im.m[0]),
                            f(im.m[1]),
                            f(im.m[2]),
                            f(im.m[3]),
                            f(im.m[4]),
                            f(im.m[5]),
                            f(e)
                        );
                        coord = format!("({} + off{k} / vec2<f32>(textureDimensions(t{map}, 0)))", tc(tci));
                    }
                }
            }
            let tname = m.tex_no[map].and_then(|t| texture_names.get(t as usize)).map(|n| n.to_ascii_lowercase()).unwrap_or_default();
            tex = if tname.starts_with("fbtex") {
                let fc = if coord.starts_with('(') {
                    format!("({} + off{k} * 2.0 / vec2<f32>(textureDimensions(t{map}, 0)))", tc(tci))
                } else {
                    tc(tci)
                };
                format!("vec4<f32>(textureSample(t{map}, s{map}, {fc}).rgb, 1.0).{}", sw(tex_sw))
            } else {
                format!("textureSampleBias(t{map}, s{map}, {coord}, mat.lod_bias[{}][{}]).{}", map / 4, map % 4, sw(tex_sw))
            };
        }
        let ras = match o.channel {
            0 | 2 | 4 => format!("i.c0.{}", sw(ras_sw)),
            1 | 3 | 5 => format!("i.c1.{}", sw(ras_sw)),
            _ => "vec4<f32>(0.0)".to_string(),
        };
        let ks = m.kcolor_sel[k];
        let kas = m.kalpha_sel[k];
        let kc = if ks < 8 {
            v3s(&f(KFRAC[ks as usize]))
        } else if (0x0C..=0x0F).contains(&ks) {
            format!("mat.konst[{}].rgb", ks - 0x0C)
        } else if ks >= 0x10 {
            v3s(&format!("mat.konst[{}][{}]", (ks - 0x10) % 4, ((ks - 0x10) >> 2).min(3)))
        } else {
            "vec3<f32>(1.0)".to_string()
        };
        let ka = if kas < 8 {
            f(KFRAC[kas as usize])
        } else if kas >= 0x10 {
            format!("mat.konst[{}][{}]", (kas - 0x10) % 4, ((kas - 0x10) >> 2).min(3))
        } else {
            "1.0".to_string()
        };
        const CI: [&str; 16] = [
            "rP.rgb", "rP.aaa", "r0.rgb", "r0.aaa", "r1.rgb", "r1.aaa", "r2.rgb", "r2.aaa", "T.rgb", "T.aaa", "RS.rgb", "RS.aaa", "vec3<f32>(1.0)",
            "vec3<f32>(0.5)", "KC", "vec3<f32>(0.0)",
        ];
        const AI: [&str; 8] = ["rP.a", "r0.a", "r1.a", "r2.a", "T.a", "RS.a", "KA", "0.0"];
        const BIAS: [&str; 4] = ["0.0", "0.5", "-0.5", "0.0"];
        const SCALE: [&str; 4] = ["1.0", "2.0", "4.0", "0.5"];
        let ci = |x: u8| CI[(x & 15) as usize];
        let ai = |x: u8| AI[(x & 7) as usize];
        let [op, bias, scale, clamp, reg] = st.color_op;
        let [aop, abias, ascale, aclamp, areg] = st.alpha_op;
        let cl3 = |x: &str| format!("clamp({x}, vec3<f32>(0.0), vec3<f32>(1.0))");
        let ca = cl3(ci(st.color_in[0]));
        let cb = cl3(ci(st.color_in[1]));
        let cc = cl3(ci(st.color_in[2]));
        let cd = ci(st.color_in[3]);
        let cexpr = if op <= 1 {
            format!("({cd} {} mix({ca}, {cb}, {cc}) + vec3<f32>({})) * {}", if op == 1 { "-" } else { "+" }, BIAS[(bias & 3) as usize], SCALE[(scale & 3) as usize])
        } else {
            format!("{cd} + {} * {cc}", cmp_c(op, &ca, &cb))
        };
        let cl1 = |x: &str| format!("clamp({x}, 0.0, 1.0)");
        let aa = cl1(ai(st.alpha_in[0]));
        let ab = cl1(ai(st.alpha_in[1]));
        let ac = cl1(ai(st.alpha_in[2]));
        let ad = ai(st.alpha_in[3]);
        let aexpr = if aop <= 1 {
            format!("({ad} {} mix({aa}, {ab}, {ac}) + {}) * {}", if aop == 1 { "-" } else { "+" }, BIAS[(abias & 3) as usize], SCALE[(ascale & 3) as usize])
        } else {
            format!("{ad} + {} * {ac}", cmp_a(aop, &aa, &ab))
        };
        let (lo, hi) = if clamp != 0 { ("0.0", "1.0") } else { ("-4.01569", "4.01176") };
        let (alo, ahi) = if aclamp != 0 { ("0.0", "1.0") } else { ("-4.01569", "4.01176") };
        let rc = regs[(reg & 3) as usize];
        let ra = regs[(areg & 3) as usize];
        let _ = writeln!(
            s,
            "    {{\n        let T = {tex};\n        let RS = {ras};\n        let KC = {kc};\n        let KA = {ka};\n        let c_ = {cexpr};\n        let a_ = {aexpr};\n        {rc} = vec4<f32>(clamp(c_, vec3<f32>({lo}), vec3<f32>({hi})), {rc}.a);\n        {ra} = vec4<f32>({ra}.rgb, clamp(a_, {alo}, {ahi}));\n    }}"
        );
        last_c = rc;
        last_a = ra;
    }
    let _ = writeln!(s, "    var o_ = vec4<f32>({last_c}.rgb, {last_a}.a);");
    s.push_str("    let q_ = floor(o_ * 255.0 + vec4<f32>(0.5));\n    o_ = (q_ - 256.0 * floor(q_ / 256.0)) / 255.0;\n");
    s.push_str("    var col = o_.rgb;\n    let a = o_.a;\n");
    let (c0, r0, logic, c1, r1) = m.alpha_compare;
    let lg = ["&&", "||", "!=", "=="][(logic & 3) as usize];
    let _ = writeln!(s, "    let pass_ = ({}) {lg} ({});\n    if (!pass_) {{ discard; }}", alpha_test(c0, r0), alpha_test(c1, r1));
    s.push_str(
        "    let ft = i32(mat.fog.x);\n    if (ft != 0 && mat.fog.z > mat.fog.y) {\n        let z = clamp((i.vz - mat.fog.y) / (mat.fog.z - mat.fog.y), 0.0, 1.0);\n        var fo = z;\n        if (ft == 4) { fo = 1.0 - exp2(-8.0 * z); } else if (ft == 5) { fo = 1.0 - exp2(-8.0 * z * z); }\n        else if (ft == 6) { fo = exp2(-8.0 * (1.0 - z)); } else if (ft == 7) { fo = exp2(-8.0 * (1.0 - z) * (1.0 - z)); }\n        col = mix(col, mat.fog_color.rgb, clamp(fo, 0.0, 1.0));\n    }\n",
    );
    s.push_str("    if (scene.options.x > 0.5) {\n        col = col * shade_;\n    }\n");
    s.push_str("    col = mix(col, mat.highlight.rgb, mat.highlight.a);\n    return vec4<f32>(col, a);\n}\n");
    s
}
