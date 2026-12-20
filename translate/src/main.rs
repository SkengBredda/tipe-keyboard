//! Tries the translator from the command line:
//! `tipe-translate [model folder] "English sentence"`.

use std::time::Instant;

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let (dir, text) = match args.as_slice() {
        [text] => (
            tipe_translate::model_dir().expect("no model folder"),
            text.clone(),
        ),
        [dir, text] => (dir.into(), text.clone()),
        _ => {
            eprintln!("usage: tipe-translate [model folder] \"English sentence\"");
            std::process::exit(2);
        }
    };
    let t = Instant::now();
    let mut tr = match tipe_translate::Translator::load(&dir) {
        Ok(t) => t,
        Err(e) => {
            eprintln!("could not load the model from {}: {e}", dir.display());
            std::process::exit(1);
        }
    };
    eprintln!("loaded in {:.1?}", t.elapsed());
    for line in text.split('\n') {
        let t = Instant::now();
        match tr.translate(line) {
            Ok(j) => println!("{line}\n  -> {j}  ({:.0?})", t.elapsed()),
            Err(e) => eprintln!("{line}: {e}"),
        }
    }
}
