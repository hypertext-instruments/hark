# Malicious code

These need a recording with bodies. HARK reads the files and never runs them, so scanning malicious
code is safe.

## A hidden script

Malicious scripts often come encoded, and decode themselves when they run:

```hark,recipe
rule hidden_script : malware {
  patterns:
    $run = /\b(eval|Function)\(\s*(atob|unescape|String\.fromCharCode)\(/ in response.body
  condition:
    $run
}
```

A few honest tools that shrink scripts do this too.

## A card skimmer

A skimmer sends what you type into a payment form to somebody else, usually encoded:

```hark,recipe
external list PAYMENT_SITES = ["pay.example"]

rule card_skimmer : malware exfil {
  meta:
    severity = "critical"
  patterns:
    $plain = /card_?num(ber)?|cc_?num(ber)?|\bcvv\b/i in request
    $base64_1 = "cardnumber" base64 base64url in request
    $base64_2 = "cc_number" base64 base64url in request
    $base64_3 = "cvv" base64 base64url in request
  condition:
    isThirdParty and
    not in_domain(request.url.host, PAYMENT_SITES) and
    any of them
}
```

Put the companies that handle your payments in `PAYMENT_SITES`. Skimmers also hide data in the
address of an image, so the rule searches the whole request.

## A command on the clipboard

A page that says “press these keys to prove that you are human” puts a command on the clipboard,
and has you run it yourself:

```hark,recipe
rule command_on_clipboard : malware {
  patterns:
    $copy = /clipboard\.writeText|execCommand\(\s*["']copy/ in response.body
    $command = /\b(powershell|mshta|cmd(\.exe)? \/c)\b/i in response.body
  condition:
    all of them
}
```

Documentation with a “copy” button can match as well.

## Lists of known bad things

If you have a list of bad domains, or of the hashes of bad files, compare with it:

```hark,recipe
external list BAD_DOMAINS = ["bad.example"]

const BAD_FILES = [
  "df01bd884d4787d2d23efaeda8c8493b98f07ff606478f02b1e8c4982961bd27"
]

rule known_bad_domain : malware {
  condition:
    in_domain(request.url.host, BAD_DOMAINS)
}

rule known_bad_file : malware {
  condition:
    sha256(response.body) in BAD_FILES
}
```

The hash is that of the decoded body, which is normally that of the file itself. It can differ for
text that was not UTF-8, since browsers convert it when they save the recording. Write hashes in
lower case.

## Regular calls to one server

A program that waits for orders calls its server again and again, at the same interval. This
compares the times between small requests to the same host:

```hark,recipe
rule regular_calls : malware {
  scope: log
  select:
    small = isThirdParty and response.content.size < 1KB
  condition:
    for any host in distinct([e.request.url.host for e in small]) : (
      with gaps = deltas([
        e.startedDateTime.epoch for e in small where e.request.url.host == host
      ]) : (
        count(gaps) >= 5 and mean(gaps) > 5s and stddev(gaps) < 0.1 * mean(gaps)
      )
    )
}
```

`deltas` gives the time between each request and the next. A small `stddev` means that these times
are nearly the same. Chats and pages that refresh themselves do this too.

## A program that pretends to be an image

See the last example in [Patterns](../rules/patterns.md#in-the-condition).
