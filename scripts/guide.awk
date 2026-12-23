# guide.awk: finds the answer that scripts/guide.sh prints. It reads all pages and sources, a few hundredths of a second, so
# there is no index that could be out of date
# the pages are the only source of every text. No answer is longer than MOST bytes, and all answers of a command have ALL at most
BEGIN {
  MOST = 6000; ALL = 12000; name = ENVIRON["GUIDE_NAME"]
  # words that say nothing about a topic
  n = split("a an the of to in on at for with and or how do does i is it my what which when where from by as be can make get use using not no that this", w, " ")
  for (i = 1; i <= n; i++) stop[w[i]] = 1
  # variables of the examples whose type has another name
  type_of["d"] = "Dimensions"; type_of["part"] = "Solid"; type_of["body"] = "Solid"; type_of["sheet"] = "Sheet"
  # types that every program has, so that their fields need no line below a call
  n = split("Solid Tolerance V2 V3 Affine Affine2 Direction Option Vec Map", w, " ")
  for (i = 1; i <= n; i++) common[w[i]] = 1
}

FNR == 1 {
  finish_declaration()
  is_page = FILENAME ~ /\.md$/; code = 0; doc = ""
  if (is_page) { page = FILENAME; sub(/.*\//, "", page); known_page[page] = 1; first_of[page] = sections + 1 }
  else { space = FILENAME; sub(/\/.*/, "", space) }
}
is_page { read_page($0); next }
{ read_source($0) }

END {
  finish_declaration()
  asked = ENVIRON["GUIDE_ASKED"]
  # for verify/guide.ts: how long the answer to each topic is, and its first line
  if (ENVIRON["GUIDE_TEST"] != "") { sizes(asked); exit }
  count = topics(asked)
  if (count == 0) { printf "%s", start(); exit }
  answers = left = ""; bad = 0
  for (t = 1; t <= count; t++) {
    one = answer(topic[t])
    if (one == "") { one = nothing(topic[t]); bad = 1 }
    if (length(one) > MOST) one = shortened(one, MOST)
    # a short answer behind a long one still goes along
    if (length(answers) + length(one) + length(left) + length(topic[t]) + 80 > ALL) { left = left " " quoted(topic[t]); continue }
    answers = answers (answers != "" ? "\n" : "") one
  }
  if (left != "") answers = answers "\nThere was no room for these, so ask again: " name left "\n"
  printf "%s", answers
  exit bad
}

function sizes(asked,   list, n, i, one, first) {
  n = split(asked, list, "\n")
  for (i = 1; i < n; i++) {
    one = answer(list[i]); first = one; sub(/\n.*/, "", first)
    print length(one) "\t" list[i] "\t" first
  }
}

# ---- pages

function read_page(line,   level, title) {
  if (line ~ /^ *```/) code = !code
  if (!code && line ~ /^#+ /) {
    level = index(line, " ") - 1; title = substr(line, level + 2); gsub(/`/, "", title)
    sections++
    s_page[sections] = page; s_level[sections] = level; s_title[sections] = title
    s_name[sections] = page (level == 1 ? "" : "#" anchor(title))
    by_name[s_name[sections]] = sections
    text[sections] = line "\n"
    return
  }
  if (line ~ /^!\[/) return
  if (!code) line = plain_links(line)
  # the kinds of lines are more than one answer can hold, so the section only has their forms
  if (!code && page == "facts.md" && line ~ /^\| Line \| It says/) { skip = 1; return }
  if (skip) { skip = 0; return }
  if (!code && page == "facts.md" && line ~ /^\| *`/ && s_title[sections] == "How to write a line") line = fact_row(line)
  text[sections] = text[sections] line "\n"
  if (!code && page == "topics.md" && line ~ /^\| /) topic_row(line)
  if (!code && (page == "errors.md" || page == "blood.md") && line ~ /^\| / && line !~ /^\| (Message|You see|---)/) error_row(line)
}
function anchor(title) { title = tolower(title); gsub(/[^a-z0-9 _-]/, "", title); gsub(/ /, "-", title); return title }
# [models.md](models.md#fits) becomes models.md#fits, which this command takes as it stands
function plain_links(line,   out, shown, to) {
  out = ""
  while (match(line, /\[[^]]*\]\([^)]*\)/)) {
    shown = substr(line, RSTART + 1, RLENGTH - 2); to = shown
    sub(/\]\(.*/, "", shown); sub(/^[^]]*\]\(/, "", to)
    if (to ~ /^#/) to = page to
    sub(/^docs\//, "", to); sub(/^\.\.\/README/, "README", to)
    out = out substr(line, 1, RSTART - 1) (to ~ ("^" shown "(#|$)") ? to : shown " (" to ")")
    line = substr(line, RSTART + RLENGTH)
  }
  return out line
}
# the words of a task in topics.md lead to the sections that stand beside them
function topic_row(line,   cell, rest) {
  split(line, cell, / \| /)
  rest = line
  while (match(rest, /[A-Za-z-]+\.md(#[a-z0-9-]+)?/)) {
    led[substr(rest, RSTART, RLENGTH)] = led[substr(rest, RSTART, RLENGTH)] " " tolower(cell[1])
    rest = substr(rest, RSTART + RLENGTH)
  }
}
# a kind of line of `check facts`, an outline, or a word that goes into a line
function fact_row(line,   cell, n) {
  sub(/^\| /, "", line); sub(/ \|$/, "", line)
  n = split(line, cell, / \| /)
  facts++; f_form[facts] = cell[1]; f_text[facts] = cell[1] "\n  " cell[2] "\n" (n > 2 ? "  For example: " cell[3] "\n" : "")
  return n > 2 ? cell[1] : "| " line " |"
}
function error_row(line,   at) {
  sub(/^\| /, "", line); sub(/ \|$/, "", line)
  at = index(line, " | ")
  rows++; r_key[rows] = substr(line, 1, at - 1); r_text[rows] = substr(line, at + 3); r_page[rows] = page
}

# ---- sources

function read_source(line) {
  if (open_kind != "") { more(line); return }
  if (line ~ /^\/\/\//) { doc = doc (doc == "" ? "" : "\n") substr(line, 5); return }
  if (line ~ /^@derive\([^)]*\)$/) return
  sub(/^@derive\([^)]*\) */, "", line)
  if (line ~ /^pub (fn|struct|enum|const|trait|shareable service) /) begin(line)
  if (open_kind == "") doc = ""
}
function begin(line,   own) {
  own = line; sub(/^pub (shareable )?/, "", own)
  open_kind = substr(own, 1, index(own, " ") - 1); own = substr(own, index(own, " ") + 1)
  match(own, /^[A-Za-z0-9_.]+/); own = substr(own, 1, RLENGTH)
  calls++
  c_name[calls] = space "." own; c_kind[calls] = open_kind; c_doc[calls] = doc; doc = ""
  c_text[calls] = ""; depth = 0
  if (!((space "." own) in call_at)) call_at[space "." own] = calls
  more(line)
}
# a function goes on up to its body, and a type up to its last brace
function more(line,   i, letter, before) {
  if (open_kind == "const") { c_text[calls] = line; open_kind = ""; return }
  if (open_kind == "fn") {
    for (i = 1; i <= length(line); i++) {
      letter = substr(line, i, 1)
      if (letter == "(" || letter == "[") depth++
      if (letter == ")" || letter == "]") depth--
      if (letter == "{") {
        before = substr(line, 1, i - 1)
        if (depth == 0 && before !~ /(fails|needs) *$/ && !(before ~ /^ *$/ && c_text[calls] ~ /(fails|needs) *$/)) {
          c_text[calls] = tidy(c_text[calls] " " before); open_kind = ""; return
        }
        depth++
      }
      if (letter == "}") depth--
    }
    c_text[calls] = tidy(c_text[calls] " " line)
    return
  }
  c_text[calls] = c_text[calls] line "\n"
  # braces in a comment do not count
  sub(/\/\/.*/, "", line)
  depth += gsub(/\{/, "", line) - gsub(/\}/, "", line)
  if (depth <= 0) open_kind = ""
}
function finish_declaration() { open_kind = "" }
function tidy(line) { gsub(/  +/, " ", line); sub(/^ /, "", line); sub(/ $/, "", line); return line }

# ---- what was asked

# each quoted text, call or section is a topic. Loose words are one topic together, as in: guide.sh snap fit
function topics(asked,   list, n, i, loose, at) {
  n = split(asked, list, "\n"); loose = 0; at = 0
  for (i = 1; i <= n; i++) {
    if (list[i] ~ /^ *$/) continue
    if (list[i] ~ /^(FAIL|WARN)$/ && list[i + 1] != "") { topic[++at] = list[i] " " list[i + 1]; i++; continue }
    if (list[i] ~ /[ .#(]/ || list[i] ~ /[A-Z_]/) { topic[++at] = list[i]; continue }
    if (loose) topic[loose] = topic[loose] " " list[i]; else { topic[++at] = list[i]; loose = at }
  }
  return at
}
function command(what) { return name " " quoted(what) }
function quoted(what) {
  gsub(/'/, "", what)
  return what ~ /^[A-Za-z0-9_.#-]+$/ ? what : "'" what "'"
}

function answer(q,   out) {
  sub(/^ +/, "", q); sub(/ +$/, "", q); gsub(/`/, "", q)
  if (q ~ /^[^ ]+\.md(#[^ ]*)?$/) return section_named(q)
  if (q ~ /^(check )?facts( |$)/) return fact_lines(q)
  # a type may have the name of a kind of error, and then its full name means the type
  if (q in call_at) return call(call_at[q])
  out = q ~ /^(FAIL|WARN) [a-z-]+/ ? check_named(q) : ""
  if (out != "") return out
  out = error_named(q)
  if (out != "") return out
  if (q ~ /^[A-Za-z_][A-Za-z0-9_.]*(\(.*)?$/) { out = call_named(q); if (out != "") return out }
  out = message(q)
  if (out != "") return out
  # STEP is the page about those files, and not each section with a step
  if ((tolower(q) ".md") in known_page) return section_named(tolower(q) ".md")
  # words would find something else than a name with a mistake
  if (q ~ /^(cad|kit|print|view|files|check)\.[A-Za-z0-9_.]+$/) return ""
  return found(q)
}

# ---- lines of check facts

# facts hole gap: each word is the first one of a line, or stands in one of its forms
function fact_lines(q,   word, n, i, k, m, form, out, had) {
  sub(/^(check )?facts */, "", q); gsub(/[^a-z ]/, " ", q)
  n = split(q, word, " "); out = ""
  for (i = 1; i <= n; i++) for (k = 1; k <= facts; k++) {
    form = f_form[k]; gsub(/[^a-z`]/, " ", form)
    if (!(k in had) && index(form, "`" word[i] " ") == 1 || index(form " ", ", `" word[i] " ") || form == "`" word[i] "`") { if (!(k in had)) out = out f_text[k]; had[k] = 1 }
  }
  if (out == "") return section_named("facts.md#how-to-write-a-line")
  return out "All kinds, and how to repeat or turn a line: " command("facts.md#how-to-write-a-line") "\n"
}

# ---- sections

function section_named(q,   i) {
  sub(/^(.*\/)?docs\//, "", q); sub(/^\.\.?\//, "", q)
  if (q in by_name) return section(by_name[q])
  sub(/#.*/, "", q)
  return q in known_page ? "There is no such section in " q ".\n" listed(first_of[q]) : ""
}
# the last section below this one
function last_below(i,   j) { for (j = i + 1; j <= sections && s_page[j] == s_page[i] && s_level[j] > s_level[i]; j++) {} return j - 1 }
function section(i,   j, to, size, out) {
  to = last_below(i); size = 0
  for (j = i; j <= to; j++) size += length(text[j])
  if (size <= MOST - 200) { out = ""; for (j = i; j <= to; j++) out = out text[j]; return "(" s_name[i] ")\n" out }
  out = "(" s_name[i] ")\n" text[i]
  return out (out ~ /\n\n$/ ? "" : "\n") listed(i)
}
# the sections of the next level
function listed(i,   j, to, level, out) {
  to = last_below(i); level = 99; out = "Its sections:\n"
  for (j = i + 1; j <= to; j++) if (s_level[j] < level) level = s_level[j]
  for (j = i + 1; j <= to; j++) if (s_level[j] == level) out = out line_of(j)
  return to > i ? out : ""
}
function line_of(i) { return "  " command(s_name[i]) "   " s_title[i] "\n" }

# ---- errors

function row(i) { return r_key[i] "\n  " r_text[i] "\n" }
# FeatureError.TooLarge, cad.TooLarge or TooLarge, also inside of a longer message. An error can hold the one that caused it, which a
# message gives as FeatureError.Shape { 0: ShapeError.Folded }, and a program as FeatureError.Shape(.Folded)
function error_named(q,   rest, one, out, i, type, kind, had) {
  rest = q; out = ""
  while (match(rest, /[A-Z][A-Za-z]*(Error|Fault|Failure)\.[A-Z][A-Za-z]*/)) {
    one = substr(rest, RSTART, RLENGTH); rest = substr(rest, RSTART + RLENGTH)
    if (!(one in had)) out = out error_kind(one)
    had[one] = 1
    if (match(rest, /^ ?(\{ 0: |\()\.?[A-Z][A-Za-z]*/) && substr(rest, RLENGTH + 1, 1) != ".") {
      one = substr(rest, 1, RLENGTH); sub(/.*[^A-Za-z]/, "", one)
      out = out kind_alone(one)
    }
  }
  if (out == "" && q ~ /^([a-z]+\.)?[A-Z][A-Za-z]*$/) {
    one = q; sub(/.*\./, "", one)
    out = kind_alone(one)
  }
  return out
}
function kind_alone(kind,   i, out) {
  out = ""
  for (i = 1; i <= rows; i++) if (names_kind(r_key[i], "", kind)) out = out row(i)
  return out
}
function error_kind(one,   type, kind, i, out, exact) {
  type = kind = one; sub(/\..*/, "", type); sub(/.*\./, "", kind)
  out = ""
  for (i = 1; i <= rows; i++) if (index(r_key[i], "`" type "." kind "`") || index(r_key[i], "`" type "." kind "(")) { out = out row(i); exact = 1 }
  if (!exact) for (i = 1; i <= rows; i++) if (names_kind(r_key[i], type, kind)) out = out row(i)
  out = "cad." one ": " variant(type, kind) "\n" out
  if (out ~ /: \n$/) return ""
  return out
}
# whether the first cell of a row has `KIND` alone, or `TYPE.X` for every kind of a type
function names_kind(key, type, kind) {
  return index(key, "`" kind "`") || index(key, "`" kind "(") || (type != "" && index(key, "`" type ".X`"))
}
# what the comment in the source says about one kind of an error
function variant(type, kind,   at, n, i, lines, note, own) {
  at = call_at["cad." type]; if (!at) at = call_at["kit." type]
  if (!at) return ""
  n = split(c_text[at], lines, "\n"); note = ""
  for (i = 2; i <= n; i++) {
    own = lines[i]; sub(/^ +/, "", own)
    if (own ~ /^\/\/\//) { note = note (note == "" ? "" : " ") substr(own, 5); continue }
    if (own ~ ("^" kind "([^A-Za-z]|$)")) return note == "" ? "no more than its name says" : note
    note = ""
  }
  return ""
}
# the line of a check. Some warn at first and fail with a limit, and the advice is the same
function check_named(q,   kind, i, n, k, span, own, rest, score, best, out) {
  kind = q; sub(/^[A-Z]+ /, "", kind); sub(/[^a-z-].*/, "", kind)
  rest = q; sub(/^[A-Z]+/, "", rest); best = 0
  for (i = 1; i <= rows; i++) {
    score[i] = 0; n = code_spans(r_key[i], span)
    for (k = 1; k <= n; k++) {
      own = span[k]
      if (sub(/^(FAIL|WARN)/, "", own)) { if (own == " " kind || index(own, " " kind " ") == 1) score[i] = 1 + (own == " " kind || rest == " " kind ? 0 : matched(own, rest)) }
      # a text of a check that stands in the table without its name
      else if (length(own) >= 16 && matched(own, rest) >= 16) score[i] = 1 + matched(own, rest)
    }
    if (score[i] > best) best = score[i]
  }
  out = ""
  for (i = 1; i <= rows; i++) if (score[i] > 0 && score[i] == best) out = out row(i)
  return out
}
# a whole message, or a piece of one. `...` in a row stands for anything, and a number for any number
function message(q,   i, n, k, span, best, score, points, out, shown) {
  # one word is a task, and says too little to be a message
  if (q ~ /^[A-Za-z]+$/ && q !~ /^println$/) return ""
  best = 0
  for (i = 1; i <= rows; i++) {
    n = code_spans(r_key[i], span); points[i] = 0
    for (k = 1; k <= n; k++) { score = matched(span[k], q); if (score > points[i]) points[i] = score }
    if (points[i] > best) best = points[i]
  }
  if (best < 6) return ""
  out = ""; shown = 0
  for (i = 1; i <= rows; i++) if (points[i] == best && shown < 4) { out = out row(i); shown++ }
  return out
}
# the pieces of code in a text. One in double backticks can have single ones inside, which a question loses too
function code_spans(text, span,   n, ticks, end, one) {
  n = 0
  while (match(text, /`+/)) {
    ticks = substr(text, RSTART, RLENGTH); text = substr(text, RSTART + RLENGTH)
    if (!(end = index(text, ticks))) break
    one = substr(text, 1, end - 1); text = substr(text, end + length(ticks))
    gsub(/`/, "", one); sub(/^ +/, "", one); sub(/ +$/, "", one)
    span[++n] = one
  }
  return n
}
function matched(span, q,   n, i, piece, sum) {
  gsub(/[0-9]+/, "0", span); gsub(/[0-9]+/, "0", q)
  if (length(q) >= 6 && index(span, q)) return length(q)
  gsub(/\.\.\.|cad\.[A-Za-z]+\.X|\(tag N\)/, "\001", span)
  n = split(span, piece, "\001"); sum = 0
  for (i = 1; i <= n; i++) {
    sub(/^ +/, "", piece[i]); sub(/ +$/, "", piece[i])
    if (piece[i] == "") continue
    if (!index(q, piece[i])) return 0
    sum += length(piece[i])
  }
  return sum
}

# ---- calls

function call_named(q,   key, parts, n, own, i, hits, last, out) {
  sub(/\(.*/, "", q); sub(/\.$/, "", q)
  if (q in call_at) return call(call_at[q])
  n = split("cad kit print files view check", parts, " ")
  for (i = 1; i <= n; i++) if ((parts[i] "." q) in call_at) return call(call_at[parts[i] "." q])
  # a value starts with a small letter, and its type with a large one
  if (q ~ /^[a-z_]+\.[a-z_0-9]+$/) {
    own = q; sub(/\..*/, "", own); last = q; sub(/.*\./, "", last)
    own = own in type_of ? type_of[own] : toupper(substr(own, 1, 1)) substr(own, 2)
    for (i = 1; i <= n; i++) if ((parts[i] "." own "." last) in call_at) return call(call_at[parts[i] "." own "." last])
  }
  last = q; sub(/.*\./, "", last); hits = 0
  # a word such as `supports` is a task, unless a model calls something of that name
  n = q ~ /\./ ? "\\." last "$" : "^(cad|kit)\\.(.*\\.)?" last "$"
  for (i = 1; i <= calls; i++) if (c_name[i] ~ n) { hits++; key = i }
  if (hits == 0) return ""
  if (hits == 1) return call(key)
  out = "Several have this name:\n"
  for (i = 1; i <= calls; i++) if (c_name[i] ~ n) out = out brief(i)
  return out
}
function signature(i,   line) { line = c_text[i]; sub(/^pub /, "", line); sub(/^fn /, "", line); return substr(c_name[i], 1, index(c_name[i], ".")) line }
function summary(i,   note) { note = c_doc[i]; sub(/\n.*/, "", note); return note }
function brief(i) { return "  " (c_kind[i] == "fn" ? signature(i) : c_name[i]) (c_doc[i] == "" ? "" : "\n    " summary(i)) "\n" }
function call(i,   out, own, had, queue, n, k, type, rest, direct) {
  own = substr(c_name[i], 1, index(c_name[i], ".") - 1)
  if (c_kind[i] == "fn" || c_kind[i] == "const") {
    out = signature(i) "\n" paragraph(c_doc[i])
    # its options, and then the types of those
    rest = c_text[i]; sub(/\) -> .*/, "", rest); n = direct = types_in(rest, own, had, queue, 0)
    for (k = 1; k <= n && k <= 6; k++) {
      # defaults and limits often stand behind the first sentence, so options come whole while there is room
      type = queue[k]; rest = k <= direct ? fields(type, 0) : ""
      out = out (rest != "" && length(out) + length(rest) <= 4000 ? rest : fields(type, 1))
      if (k == 1 || k <= first_types) n = types_in(c_text[type], own, had, queue, n)
      if (k == 1) first_types = n
    }
  } else out = fields(i, 0) methods(i)
  return out mentions(i)
}
function paragraph(note) { if (note == "") return ""; gsub(/\n/, "\n  ", note); gsub(/\n  \n/, "\n", note); return "  " note "\n" }
# the open types that a signature or a type names
function types_in(source, own, had, queue, n,   type, at) {
  gsub(/\/\/[^\n]*/, "", source); source = source " "
  while (match(source, /(cad\.|print\.)?[A-Z][A-Za-z0-9]*[^A-Za-z0-9.(]/)) {
    type = substr(source, RSTART, RLENGTH - 1); source = substr(source, RSTART + RLENGTH - 1)
    at = call_at[type ~ /\./ ? type : own "." type]
    sub(/.*\./, "", type)
    if (!at || type in common || at in had || c_kind[at] !~ /^(struct|enum)$/ || c_text[at] ~ /priv / || type ~ /Error$/) continue
    had[at] = 1; queue[++n] = at
  }
  return n
}
# a type with a line for each field. A short one has only the first sentence of each comment
function fields(i, is_short,   out, body, lines, n, k, own, note, list, m, item) {
  out = c_name[i] " " c_kind[i] (c_doc[i] == "" ? "" : is_short ? ": " summary(i) : "\n" paragraph(c_doc[i])); sub(/\n$/, "", out); out = out "\n"
  body = c_text[i]; sub(/^[^{]*\{/, "", body); sub(/\} *\n*$/, "", body)
  if (c_kind[i] ~ /^(trait|shareable|service)$/) return out body "\n"
  n = split(body, lines, "\n"); note = ""
  for (k = 1; k <= n; k++) {
    own = tidy(lines[k])
    if (own == "") continue
    if (own ~ /^\/\/\//) { note = note (note == "" ? "" : " ") substr(own, 5); continue }
    if (own ~ /^\/\//) continue
    m = pieces(own, list)
    for (item = 1; item <= m; item++) {
      own = list[item]
      if (own == "" || own ~ /^priv /) continue
      sub(/^pub /, "", own)
      if (is_short) sub(/\. .*/, "", note)
      out = out "  " own (note == "" ? "" : "  // " note) "\n"
    }
    note = ""
  }
  return out
}
# splits at the commas that no bracket holds
function pieces(line, list,   i, letter, depth, n, part) {
  n = 0; part = ""; depth = 0
  for (i = 1; i <= length(line); i++) {
    letter = substr(line, i, 1)
    if (letter ~ /[(<{[]/) depth++
    if (letter ~ /[)}\]]/ || (letter == ">" && substr(line, i - 1, 1) != "-")) depth--
    if (letter == "," && depth == 0) { list[++n] = tidy(part); part = ""; continue }
    part = part letter
  }
  list[++n] = tidy(part)
  return n
}
# the methods of a type, by name when they are many, and what gives one
function methods(i,   k, out, names, own, last, giver, n) {
  own = c_name[i]; out = ""; names = ""; giver = ""; n = 0
  last = own; sub(/.*\./, "", last)
  for (k = 1; k <= calls; k++) {
    if (index(c_name[k], own ".") == 1) { out = out brief(k); names = names " " substr(c_name[k], length(own) + 2) }
    else if (c_kind[k] == "fn" && c_text[k] ~ ("-> (Vec<|Option<)?([a-z]+\\.)?" last "([^A-Za-z]|$)") && n++ < 8) giver = giver " " c_name[k]
  }
  if (giver != "") giver = "Given by:" giver "\n"
  if (out == "") return giver
  return (length(out) > 3000 ? "Methods, each of them a topic such as " own "." substr(names, 2, index(substr(names, 2) " ", " ") - 1) ":" names "\n" : "Methods:\n" out) giver
}
# the sections that say most about a call
function mentions(i,   k, bare, count, best, second, most, next_most, rest) {
  bare = c_name[i]; sub(/.*\./, "", bare); best = second = most = next_most = 0
  for (k = 1; k <= sections; k++) {
    if (s_page[k] ~ /^(parity|design|kernel|README|topics|agents)\.md$/) continue
    # most sections do not have it at all, and counting is slow
    if (!index(text[k], bare)) continue
    rest = text[k]; count = gsub("(^|[^A-Za-z_])" bare "([^A-Za-z_]|$)", "&", rest)
    if (count > most) { second = best; next_most = most; best = k; most = count } else if (count > next_most) { second = k; next_most = count }
  }
  if (!best) return ""
  return "In the guides: " name " " s_name[best] (second ? " " s_name[second] : "") "\n"
}

# ---- words

function stem(word) { if (word ~ /ies$/) sub(/ies$/, "y", word); else if (length(word) > 3 && word !~ /ss$/) sub(/s$/, "", word); return word }
# whether a text has a word that starts with this one
function has(source, word) { return index(source, " " word) || index(source, "-" word) }
function words_of(source) { source = " " tolower(source); gsub(/[^a-z0-9-]+/, " ", source); return source }
function found(q,   n, i, k, w, word, m, in_title, in_text, rare, score, all, title, order, out, hits, best, second, shown, source) {
  n = split(words_of(q), w, " "); m = 0
  for (k = 1; k <= n; k++) if (!(w[k] in stop)) word[++m] = stem(w[k])
  if (m == 0) return ""
  for (i = 1; i <= sections; i++) {
    title[i] = words_of(s_title[i] " " (s_level[i] == 1 ? s_page[i] : ""))
    if (!(i in s_words)) s_words[i] = words_of(text[i])
    source = s_words[i]
    for (k = 1; k <= m; k++) {
      in_title[i, k] = has(title[i], word[k]); in_text[i, k] = has(led[s_name[i]], word[k]) ? 2 : has(source, word[k]) ? 1 : 0
      if (in_title[i, k] || in_text[i, k]) rare[k]++
    }
  }
  hits = 0
  for (i = 1; i <= sections; i++) {
    score[i] = 0; all = 1
    for (k = 1; k <= m; k++) {
      if (!in_title[i, k] && !in_text[i, k]) { all = 0; continue }
      score[i] += log(1 + sections / rare[k]) * (in_title[i, k] ? 6 : in_text[i, k] == 2 ? 4 : 1)
    }
    # pages for people who change BloodCAD itself, or who want an overview
    if (s_page[i] ~ /^(parity|design|kernel|README|topics|agents)\.md$/) score[i] /= 4
    if (!all) score[i] /= 3
    if (score[i] > 0) hits++
  }
  out = ""
  best = top(score, sections); 
  if (!best) return calls_about(word, m)
  best_score = score[best]; score[best] = 0; second = top(score, sections)
  if (best_score >= 5 * m && (!second || best_score > 1.5 * score[second])) {
    out = section(best); hits = "Also:\n"; shown = 0
    while (second && shown < 3 && score[second] > best_score / 4) { hits = hits line_of(second); score[second] = 0; second = top(score, sections); shown++ }
    source = calls_about(word, m)
    if (length(out) + length(hits) + length(source) + 200 > MOST) source = ""
    return out (shown ? "\n" hits : "") source
  }
  out = "Sections about this, best first:\n" line_of(best); shown = 1
  while (second && shown < 7 && score[second] > best_score / 5) { out = out line_of(second); score[second] = 0; second = top(score, sections); shown++ }
  return out calls_about(word, m)
}
function top(score, n,   i, best) { best = 0; for (i = 1; i <= n; i++) if (score[i] > 0 && (!best || score[i] > score[best])) best = i; return best }
# calls whose name or first line has all the words
function calls_about(word, m,   i, k, own, note, points, sum, out, best, shown) {
  for (i = 1; i <= calls; i++) {
    own = c_name[i]; gsub(/[._]/, " ", own); gsub(/[A-Z]/, " &", own); own = words_of(own); note = words_of(summary(i)); sum = 0
    for (k = 1; k <= m; k++) { if (has(own, word[k])) sum += 3; else if (has(note, word[k])) sum += 1; else { sum = 0; break } }
    points[i] = c_kind[i] == "const" ? 0 : sum
  }
  out = ""
  for (shown = 0; shown < 6; shown++) { best = top(points, calls); if (!best) break; points[best] = 0; out = out "  " command(c_name[best]) "   " summary(best) "\n" }
  return out == "" ? "" : "Calls and types:\n" out
}

# ---- when there is no answer, or no question

# titles and calls that share the most groups of three letters with the topic
function nothing(q,   i, k, w, score, points, source, own, out, shown, best) {
  own = tolower(q); gsub(/[^a-z0-9]/, "", own)
  for (i = 1; i <= sections + calls; i++) {
    source = i <= sections ? s_title[i] : substr(c_name[i - sections], index(c_name[i - sections], ".") + 1)
    source = tolower(source); gsub(/[^a-z0-9]/, "", source); points[i] = 0
    for (k = 1; k + 2 <= length(own); k++) if (index(source, substr(own, k, 3))) points[i]++
    points[i] = points[i] < 2 ? 0 : points[i] / (length(source) + length(own))
  }
  out = "Nothing about \"" q "\"."
  for (shown = 0; shown < 6; shown++) {
    best = top(points, sections + calls); if (!best) break
    points[best] = 0
    out = out (shown ? "" : " The nearest:") "\n  " (best <= sections ? command(s_name[best]) "   " s_title[best] : command(c_name[best - sections]) "   " summary(best - sections))
  }
  return out "\n" (shown ? "" : "All tasks: " command("topics.md") "\n")
}
function start(   out) {
  out = name " WORDS ...   prints only the answer to one or more of these:\n"
  out = out "  a task          " command("snap fit") "\n  a call or type  " command("cad.fillet") "\n  a section       " command("models.md#fits") "\n  an error        " command("FeatureError.TooLarge") ", or the message in quotes\n"
  return out "\n" text[by_name["topics.md"]]
}
# keeps whole lines, and says that something is missing
function shortened(source, most,   end) {
  end = "... the rest is left out, so ask for less at once\n"
  source = substr(source, 1, most - length(end) - 1)
  sub(/[^\n]*$/, "", source)
  return source end
}
