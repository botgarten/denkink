"""Changes a copy of Rune for Wine: windows/build-for-wine.sh runs this. Never for what others get.

- The compiler for shaders there knows neither arrays of samplers nor `Load` of a buffer that can be written, both of which
  the one of Microsoft does. What is drawn stays the same.
- Once a program has asked for a repaint with RDW_INTERNALPAINT, its queue of messages never rests again there. A program in C
  with nothing else in it does the same. With RDW_INVALIDATE it rests, and then one can see whether the app does."""

import glob
p=glob.glob('/usr/local/cargo/git/checkouts/rune-*/d790206/crates/rune-wgsl/src/hlsl/mod.rs')[0]
s=open(p).read()
s=s.split('\n/// TEST ONLY')[0].replace('one_by_one(w.out)','w.out')
if 'one_by_one' not in s:
    s=s.replace("Ok(HlslOutput { source: w.out, entry_points: eps })","Ok(HlslOutput { source: one_by_one(w.out), entry_points: eps })")
    s+='''
/// TEST ONLY: nor how to read a buffer that can be written, and these functions are not used.
fn by_fours(mut out: String) -> String {
    let mut from = 0;
    while let Some(i) = out[from..].find(" _rune_load_rw_").map(|i| i + from) {
        let name: String = out[i + 1..].chars().take_while(|c| c.is_ascii_alphanumeric() || *c == '_').collect();
        let start = out[..i].rfind('\\n').map_or(0, |n| n + 1);
        let end = i + out[i..].find("\\n}\\n").unwrap() + 3;
        if out.matches(&format!("{name}(")).count() == 1 { out.replace_range(start..end, ""); from = start; } else { from = end; }
    }
    out
}

/// TEST ONLY: Wine's compiler knows no arrays of samplers.
fn one_by_one(source: String) -> String {
    const N: usize = 12;
    let source = by_fours(source);
    if !source.contains("_SamplerHeap[2048]") { return source; }
    let mut names = Vec::new();
    let mut out = String::new();
    for l in source.lines() {
        if l.starts_with("SamplerState _SamplerHeap[2048]") {
            for i in 0..N { out += &format!("SamplerState _S{i} : register(s{i}, space0);\\n"); }
        } else if let Some((name, at)) = l.strip_prefix("#define ").and_then(|l| l.split_once(" _SamplerHeap[")) {
            names.push((name.to_string(), at.trim_end_matches(']').to_string() + "]"));
        } else { out += l; out.push('\\n'); }
    }
    for (name, at) in names {
        for method in ["Sample", "SampleLevel", "SampleGrad", "SampleBias"] {
            let key = format!(".{method}({name},");
            let mut from = 0;
            while let Some(i) = out[from..].find(&key).map(|i| i + from) {
                let b = out.as_bytes();
                let mut start = i;
                while start > 0 && (b[start - 1].is_ascii_alphanumeric() || b[start - 1] == b'_') { start -= 1; }
                let args = i + key.len();
                let (mut end, mut deep) = (args, 1);
                while deep > 0 { match b[end] { b'(' => deep += 1, b')' => deep -= 1, _ => {} } end += 1; }
                let (tex, rest) = (out[start..i].to_string(), out[args..end - 1].to_string());
                let mut new = String::from("(");
                for k in 0..N - 1 { new += &format!("{at} == {k} ? {tex}.{method}(_S{k},{rest}) : "); }
                new += &format!("{tex}.{method}(_S{},{rest}))", N - 1);
                out.replace_range(start..end, &new);
                from = start + new.len();
            }
        }
    }
    out
}
'''
    open(p,'w').write(s)

for p in glob.glob('/usr/local/cargo/git/checkouts/rune-*/d790206/crates/rune-*/src/**/*.rs', recursive=True):
    s = open(p).read()
    t = s.replace('ptr::null_mut(), RDW_INTERNALPAINT)', 'ptr::null_mut(), 1 /* RDW_INVALIDATE */)')
    if s != t:
        open(p, 'w').write(t)
