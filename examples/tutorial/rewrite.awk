# The rewrite, first attempt, case-sensitive (this is what an agent typically writes on the first try).
{
  line = $0
  while (match(line, /[A-Za-z]+/)) {
    count[substr(line, RSTART, RLENGTH)]++
    line = substr(line, RSTART + RLENGTH)
  }
}
END {
  for (w in count) print count[w], w | "sort -k1,1nr | head -n 3"
}
