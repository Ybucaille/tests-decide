# The fix: lowercase the input before matching, as the original does.
{
  line = tolower($0)
  while (match(line, /[a-z]+/)) {
    count[substr(line, RSTART, RLENGTH)]++
    line = substr(line, RSTART + RLENGTH)
  }
}
END {
  for (w in count) print count[w], w | "LC_ALL=C sort -k1,1nr -k2,2 | head -n 3"
}
