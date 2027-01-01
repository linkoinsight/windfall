# Other people's code that is part of the program

## tinyasr

Speech recognition, https://github.com/dkaraush/tinyasr at commit `c2e03f26442ab2e4b9e14c3919a85eede2f86d84` (29 December 2026), Apache-2.0. Only `src`, `Cargo.toml`, `LICENSE` and `README.md` were taken. Never take the package from crates.io: version 0.1.0 there is under the GPL.

It is ours to mend: nothing is taken over from the maker unseen, and what he changes is looked at with `gh api repos/dkaraush/tinyasr/compare/c2e03f2...main`. The files of the model stay his.

What was changed:

Outsiders' lines from the time under the GPL
- Taken out: `516f9e03` and `d1adfce4`, a level of kernels for processors with AVX and without AVX2 (`src/kernels.rs`). What stands there again is the maker's own code from before them; nothing of theirs was written anew. Those processors now go the way of SSE2.
- Nothing to take out: `be6f16d8`, threads for the language finder, only touches the maker's web page, which was never here.
- The rest is by the maker (90 of 94 commits, under two names), but for one that only changed `Cargo.toml`, which is ours.

Taken out because nothing here uses it
- the C interfaces (`ffi.rs`, `lid/ffi.rs`), WebAssembly, no_std, 32-bit ARM, threads lent by the host (`tinypar.rs`, `par::Exec::Host`), `lid/gemm.rs`;
- `session.rs` (kept all sound for good in silence), `file.rs`, streaming with a state in `model.rs`, sentences and word times for subtitles in `text.rs`, phrases picked out of running text in `context.rs`;
- settings through environment variables, but for `TINYASR_X86`, `TINYASR_INT8`, `TINYASR_INT_X86` and `TINYASR_KERNEL`, which the tests need.

New
- `lib.rs`: one piece of sound goes in whole; its words and whether the speaker seems to have finished come out of the same pass of the encoder;
- one pool of threads for everything (`Threads`), and a pass that is no longer wanted is given up between two layers or two frames;
- how sure a word is comes from all its pieces that have a letter or figure, and among the pieces only: that nothing might have been written at that moment is left out (a word that comes a frame later is no less sure). Right and wrong words of 30 clips are told apart better by it: the area under the curve went from 0.70 to 0.86 in English, 0.66 to 0.73 in French, 0.83 to 0.91 in German, and stayed 0.74 in Swedish;
- `words` can be asked to favour writing something (`pull`): of 550 real recordings of ten short English words 312 came out right without it and 442 with it.

Mended
- `vad.rs`: a chunk of another length than 512 stopped the program; one sample that is not a number made it deaf for good;
- `lib.rs`: the same for sound that goes to the recognizer and the language finder; pieces under 0.16 s were dropped, now anything under 0.4 s is filled up with silence;
- `context.rs`: a hint that the model writes with one piece was thrown away, which is most short names;
- `zapformer.rs`: under 9 frames ran below zero; a file whose stacks do not divide the largest one was read past its rows;
- `lid/mod.rs`: a file with a width of 2 or no languages divided by zero.
