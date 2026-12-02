//! Prints the monitors and the shell's desktop window tree.

fn main() {
    #[cfg(windows)]
    {
        piko_platform::init();
        for monitor in piko_platform::monitors() {
            println!("{monitor:?}");
        }
        println!("{}", piko_platform::describe_desktop());
    }
}
