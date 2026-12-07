re 0.2 canonical
unit @echo
cap %uaaaaaaa: uid("aaaaaaaaaaaaaaaaaaaaaaaaaa"): @input = fs.read@0.1.0
cap %uaaaaaab: uid("aaaaaabaaaaaaaaaaaaaaaaaaa"): @stdout = process.stdout@0.1.0
fn %uaaaaaac: uid("aaaaaacaaaaaaaaaaaaaaaaaaa"): @main -> process.status {
  literal %uaaaaaaf: uid("aaaaaafaaaaaaaaaaaaaaaaaaa"): fs.path = "in.txt"
  literal %uaaaaaam: uid("aaaaaamaaaaaaaaaaaaaaaaaaa"): int = 1
  let %uaaaaaad: uid("aaaaaadaaaaaaaaaaaaaaaaaaa"): %contents = call %uaaaaaae: uid("aaaaaaeaaaaaaaaaaaaaaaaaaa"): @input.read_file(path: %uaaaaaaf)
  return %uaaaaaag: uid("aaaaaagaaaaaaaaaaaaaaaaaaa"): match %uaaaaaah: uid("aaaaaahaaaaaaaaaaaaaaaaaaa"): %uaaaaaad {
    branch %uaaaaaak: uid("aaaaaakaaaaaaaaaaaaaaaaaaa"): err => call %uaaaaaal: uid("aaaaaalaaaaaaaaaaaaaaaaaaa"): process.exit@0.1.0(code: %uaaaaaam)
    branch %uaaaaaai: uid("aaaaaaiaaaaaaaaaaaaaaaaaaa"): ok(%text) => call %uaaaaaaj: uid("aaaaaajaaaaaaaaaaaaaaaaaaa"): @stdout.write(data: %uaaaaaai)
  }
}
