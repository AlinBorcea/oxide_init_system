use oxide::data::{pager::pager::{Pager, SlicePager}};
use oxide::data::pager::simple_pager::SimplePager;
use oxide::data::pager::pager_set::PagerSet;
use oxide::data::pager::multi_pager::MultiPager;

#[test]
fn general_pager() {
    let mut pager = SimplePager::new(2, 64, 16, 8, 1, 1).expect("valid pager config");

    let h1 = pager.append(c"/etc/fstab").expect("fits within max size and page");
    assert_eq!(pager.find(&h1), c"/etc/fstab");

    // Larger than maximum_str_size (16 bytes)
    let too_long = c"/very/long/path/exceeding/limit";
    assert!(pager.append(too_long).is_none());
    assert_eq!(pager.find(&h1), c"/etc/fstab");

    let mut simple = SimplePager::new(2, 24, 16, 8, 1, 1).expect("valid SimplePager");
    let h1 = simple.append(c"/etc/init").expect("page 1 fit");
    let h2 = simple.append(c"/usr/bin/oxide").expect("next fit / page rollover");
    assert_eq!(simple.find(&h1), c"/etc/init");
    assert_eq!(simple.find(&h2), c"/usr/bin/oxide");

    let mut set = PagerSet::new(2, 64, 32, 8, 1, 1).expect("valid PagerSet");
    let s1 = set.append(c"/run/oxide").expect("first insert");
    let _s2 = set.append(c"/run/oxide.sock").expect("distinct string");
    let s1_dup = set.append(c"/run/oxide").expect("duplicate lookup");
    assert_eq!(s1, s1_dup);
    assert_eq!(set.find(&s1), c"/run/oxide");

}

#[test]
fn multi_pager() {
    let mut str_pager = SimplePager::new(2, 64, 32, 8, 1, 1).expect("valid SimplePager");
    let mut set_pager = PagerSet::new(2, 64, 32, 8, 1, 1).expect("valid PagerSet");
    let mut multi_pager = MultiPager::new(2, 128, 64, 8, 1, 1).expect("valid MultiPager");

    // Handles produced by the first two pagers
    let h1= str_pager.append(c"/etc/passwd").expect("append to first pager");
    let h2= set_pager.append(c"/run/oxide.sock").expect("append to second pager");

    // Store both handles as a slice inside MultiPager
    let deps = [h1, h2];
    let list_handle = multi_pager.append(&deps).expect("append handle slice to MultiPager");

    let stored = multi_pager.find(&list_handle);
    assert_eq!(stored.len(), 2);
    assert_eq!(stored[0], h1);
    assert_eq!(stored[1], h2);

    // Confirm the inner handles still resolve on their source pagers
    let _ = str_pager.find(&stored[0]);
    let _ = set_pager.find(&stored[1]);
    assert_eq!(str_pager.find(&stored[0]), c"/etc/passwd");
    assert_eq!(set_pager.find(&stored[1]), c"/run/oxide.sock");
}

#[test]
fn allocates_new_pages_when_initial_space_runs_out() {
    // Start with 1 small page of 32 bytes, max string 16 bytes,
    // initial 2 position slots, and resize increments of 1 for both pages and positions.
    let mut pager = SimplePager::new(1, 32, 16, 2, 1, 1).expect("valid SimplePager config");

    let items = [
        c"/etc/passwd",
        c"/etc/fstab",
        c"/usr/bin/oxide",
        c"/run/oxide",
        c"/sys/fs/cgroup",
        c"/var/log",
    ];

    let mut handles = [None; 6];
    for (idx, item) in items.iter().enumerate() {
        let handle = pager
            .append(item)
            .unwrap_or_else(|| panic!("expected append #{idx} to allocate new page/slot"));
        handles[idx] = Some(handle);
    }

    // Verify every handle allocated before and after page expansion still resolves cleanly
    for (idx, expected) in items.iter().enumerate() {
        let handle = handles[idx].as_ref().expect("recorded handle");
        assert_eq!(pager.find(handle), *expected);
    }
}