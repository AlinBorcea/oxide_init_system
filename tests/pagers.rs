use oxide::data::{self, pager::pager::Pager};


#[test]
fn general_pager() {
    let pager_opt = data::pager::simple_pager::SimplePager::new(1, 512, 64, 20, 20, 100);
    let mut pager = pager_opt.unwrap();
    let handle = pager.append(c"Some");
    assert!(handle.is_some());
}