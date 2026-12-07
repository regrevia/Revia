re 0.2 compact
unit @echo
cap @input: fs.read@0.1.0
cap @stdout: process.stdout@0.1.0
fn @main() -> process.status {
  %contents = @input.read_file("in.txt")
  return match %contents {
    ok(%text) => @stdout.write(%text)
    err(_) => process.exit(1)
  }
}
