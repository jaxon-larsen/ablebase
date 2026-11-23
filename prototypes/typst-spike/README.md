# Typst in-process spike (throwaway)

**Question:** Can Skillsbase compile Typst in-process and use PDF `page_count` as packer ground truth?

**Run:**

```bash
cd prototypes/typst-spike
cargo run
```

Expect `page_count=1` for the fictional demo resume and `out/demo.pdf`.

Not production code — answers the design question, then informs `docs/packer.md` calibration.
