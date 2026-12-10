# The rewrite, first attempt, case-sensitive (this is what an agent typically writes on the first try).
{
  line = $0
  while (match(line, /[A-Za-z]+/)) {
    count[substr(line, RSTART, RLENGTH)]++
    line = substr(line, RSTART + RLENGTH)
  }
}
END {
  for (w in count) print count[w], w | "LC_ALL=C sort -k1,1nr -k2,2 | head -n 3"
}
