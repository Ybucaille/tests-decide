# The rewrite, first attempt (this is what an agent typically writes on the first try).
{
  line = tolower($0)
  while (match(line, /[a-z]+/)) {
    count[substr(line, RSTART, RLENGTH)]++
    line = substr(line, RSTART + RLENGTH)
  }
}
END {
  for (w in count) print count[w], w | "sort -k1,1nr | head -n 3"
}
