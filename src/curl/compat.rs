const TABLE: &str = include_str!("../../compatibility.tsv");
pub fn verified(a: &str, b: &str, headset: bool) -> bool {
    matched(a, b, headset).is_some()
}
pub fn matched(a: &str, b: &str, headset: bool) -> Option<&'static str> {
    let i = if headset { 3 } else { 1 };
    TABLE.lines().skip(1).find_map(|l| {
        let v: Vec<_> = l.trim().split('\t').collect();
        (v.len() == 5 && a.len() == 64 && b.len() == 64 && v[i] == a && v[i + 1] == b).then(|| v[0])
    })
}
pub fn versions() -> String {
    let mut names = Vec::new();
    for l in TABLE.lines().skip(1) {
        if let Some(v) = l.split('\t').next() {
            if !v.is_empty() && !names.contains(&v) {
                names.push(v)
            }
        }
    }
    names.join(", ")
}
pub fn warning() -> String {
    format!("此版本 SteamVR 可能不兼容，当前兼容版本为：{}", versions())
}
#[cfg(test)]
mod test {
    use super::*;
    #[test]
    fn unknown() {
        assert!(!verified(&"0".repeat(64), &"1".repeat(64), false));
        assert!(warning().contains("2.19.7"));
    }
}
