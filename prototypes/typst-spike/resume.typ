// Spike template — fictional persona only. Education → Experience → Projects → Skills → Awards.
#set page(paper: "us-letter", margin: (x: 0.6in, y: 0.5in))
#set text(font: "Libertinus Serif", size: 10pt)
#set par(leading: 0.45em)

#let section(title) = {
  v(0.55em)
  text(weight: "bold", size: 10.5pt, upper(title))
  v(-0.25em)
  line(length: 100%, stroke: 0.6pt + rgb("#333"))
  v(0.25em)
}

#let job(role, org, loc, dates) = {
  text(weight: "bold", role)
  h(1fr)
  text(size: 9pt, dates)
  linebreak()
  text(style: "italic", size: 9.5pt, org + " — " + loc)
  v(0.15em)
}

#let bullet(body) = {
  pad(left: 0.9em, {
    box(width: 0.7em, [•])
    box(width: 100% - 0.7em, body)
  })
  v(0.12em)
}

// --- Header ---
#align(center)[
  #text(size: 16pt, weight: "bold")[Alex Rivera]
  #v(0.2em)
  #text(size: 9pt)[Portland, OR · alex.rivera.demo\@example.com · github.com/alex-rivera-demo]
]

#section("Education")
#job(
  "B.S. Computer Science",
  "Cascade State University",
  "Eugene, OR",
  "Expected May 2027",
)
#text(size: 9.5pt)[Minor in Data Analytics · GPA 3.7]

#section("Experience")
#job(
  "Software Engineering Intern",
  "Northwind Analytics",
  "Remote",
  "Jun 2025 – Aug 2025",
)
#bullet[Built a Python ETL that loaded 2M daily events into PostgreSQL with idempotent retries]
#bullet[Cut dashboard query latency 40% by adding indexes and rewriting three slow joins]
#bullet[Wrote integration tests in pytest covering failure paths for the ingestion worker]

#job(
  "Teaching Assistant — Intro to Programming",
  "Cascade State University",
  "Eugene, OR",
  "Jan 2025 – Present",
)
#bullet[Mentored 40 students weekly on Python fundamentals, debugging, and code review habits]
#bullet[Automated assignment smoke checks with a small CLI, reducing grading setup time]
#bullet[Held office hours focused on testing and clear commit messages]

#section("Projects")
#job(
  "ShelfMark — personal reading tracker",
  "Personal project",
  "GitHub",
  "2025",
)
#bullet[SQLite-backed Rust CLI to log books, tags, and notes with export to CSV]
#bullet[Added fuzzy search over titles and tags with ranked results under 5ms locally]

#job(
  "Campus Events API",
  "Course project",
  "CS 310",
  "2024",
)
#bullet[REST API in FastAPI with JWT auth and Postgres models for clubs and RSVPs]

#section("Skills")
#text(size: 9.5pt)[
  *Languages:* Python, SQL, Rust, TypeScript \
  *Tools:* PostgreSQL, Git, Docker, pytest
]

#section("Awards")
#text(size: 9.5pt)[Dean’s List — Cascade State University (2024, 2025)]
