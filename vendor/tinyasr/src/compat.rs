// Changed for Windfall: see ../../README.md.
//! Names of weights put together without `format!`, which would bring much code along.

#[inline(never)]
pub(crate) fn cat2(a: &str, b: &str) -> alloc::string::String {
    let mut s = alloc::string::String::with_capacity(a.len() + b.len());
    s.push_str(a);
    s.push_str(b);
    s
}

#[inline(never)]
pub(crate) fn cat3(a: &str, b: &str, c: &str) -> alloc::string::String {
    let mut s = alloc::string::String::with_capacity(a.len() + b.len() + c.len());
    s.push_str(a);
    s.push_str(b);
    s.push_str(c);
    s
}

#[inline(never)]
pub(crate) fn cat_idx(a: &str, mut i: usize, b: &str) -> alloc::string::String {
    let mut buf = [0u8; 20];
    let mut p = 20;
    loop {
        p -= 1;
        buf[p] = b'0' + (i % 10) as u8;
        i /= 10;
        if i == 0 {
            break;
        }
    }
    let digits = &buf[p..];
    let mut s = alloc::string::String::with_capacity(a.len() + digits.len() + b.len());
    s.push_str(a);
    for &d in digits {
        s.push(d as char);
    }
    s.push_str(b);
    s
}
