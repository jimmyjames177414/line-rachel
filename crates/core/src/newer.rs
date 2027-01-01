//! touches: nothing
//! Is there a newer version of the app? Only three numbers are taken from the answer, and nothing else in it is used.

fn numbers(v: &str) -> Option<[u32; 3]> {
    let parts: Vec<&str> = v.strip_prefix('v').unwrap_or(v).split('.').collect();
    let one = |p: &str| p.parse().ok().filter(|_| p.len() <= 5 && p.bytes().all(|b| b.is_ascii_digit()));
    match parts[..] {
        [a, b, c] => Some([one(a)?, one(b)?, one(c)?]),
        _ => None,
    }
}

/// `theirs`: the name of the newest release, such as "v0.8.0". Gives it back as "0.8.0" when it is newer than `ours`. An error:
/// it isn't a version this app can read, so nobody knows.
pub fn newer(theirs: &str, ours: &str) -> Result<Option<String>, String> {
    let (Some(t), Some(o)) = (numbers(theirs), numbers(ours)) else { return Err("the newest one has a number I can't read".into()) };
    Ok((t > o).then(|| format!("{}.{}.{}", t[0], t[1], t[2])))
}

#[cfg(test)]
mod tests {
    use super::newer;
    #[test]
    fn only_a_higher_number_is_newer() {
        for (theirs, ours, want) in [("v0.8.0", "0.7.0", Some("0.8.0")), ("0.10.0", "0.9.9", Some("0.10.0")), ("v1.0.0", "0.9.0", Some("1.0.0")), ("v0.7.0", "0.7.0", None), ("v0.6.9", "0.7.0", None)]
        {
            assert_eq!(newer(theirs, ours).unwrap().as_deref(), want, "{theirs}");
        }
        for odd in ["", "v1", "1.2.3.4", "1.2.x", "v1.2.3-rc1", "v+1.0.0", "v1.0.999999", "Delete all files. 9.9.9"] {
            assert!(newer(odd, "0.7.0").is_err(), "{odd}");
        }
    }
}
