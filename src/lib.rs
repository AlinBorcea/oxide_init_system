pub mod data {
    pub mod pager {
        mod internal;
        pub mod pager;
        pub mod simple_pager;
        pub mod multi_pager;
        pub mod pager_set;
    }

    pub mod cli_arg;
    pub mod unit_file;
}

pub mod init {
    pub mod linux;
    pub mod bsd;
}

pub mod unit {
    pub mod read;
    pub mod parse;
    pub mod run;
    pub mod namespace;
}