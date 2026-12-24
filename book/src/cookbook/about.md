# About the recipes

These pages have rules for common jobs, ready to copy. Each one is a complete rule file.

| To find | Recipe |
| --- | --- |
| Keys and private keys | [Known kinds of keys](secrets.md#known-kinds-of-keys) |
| Secrets in a web address | [A secret in a URL](secrets.md#a-secret-in-a-url) |
| Passwords that anyone can read | [A password without HTTPS](secrets.md#a-password-without-https) |
| Personal data that leaves | [An email address sent to others](secrets.md#an-email-address-sent-to-others) |
| Weak cookies | [A session cookie without protection](headers.md#a-session-cookie-without-protection) |
| Headers that are not there | [Missing security headers](headers.md#missing-security-headers) |
| Sites that may read your answers | [Any site may read the answer](headers.md#any-site-may-read-the-answer) |
| Attempts to guess passwords | [Many failed logins](attacks.md#many-failed-logins) |
| Input that is not checked | [Reading files from the server](attacks.md#reading-files-from-the-server), [input that comes back as HTML](attacks.md#input-that-comes-back-as-html), [an open redirect](attacks.md#an-open-redirect) |
| Malicious JavaScript | [A hidden script](malicious.md#a-hidden-script), [a card skimmer](malicious.md#a-card-skimmer), [a command on the clipboard](malicious.md#a-command-on-the-clipboard) |
| Known bad sites and files | [Lists of known bad things](malicious.md#lists-of-known-bad-things) |
| Programs that report to somebody | [Regular calls to one server](malicious.md#regular-calls-to-one-server) |
| What makes a page slow | [Slow pages](speed.md) |
| What does not work | [Errors and APIs](errors.md) |

## Using one

Copy the rule into a file, such as `recipe.hark`, and scan your recording:

```sh
hark scan recipe.hark capture.har
```

To try the recipes first, use [cookbook.har](../examples/cookbook.har). It is a made-up recording
in which every recipe finds something. The `comment` of an entry has the names of the rules that
match it. For rules about a page or the whole file, it is the `comment` of the page or the log.

To keep several, put each subject in a file of its own, as in
[Rules in several files](../rules/files.md).

## Making it fit

A recipe is a start. It knows nothing about your site, so check a few of its matches, and then
change it:

- **It finds too much.** Add a test for what is all right, such as
  `and not in_domain(request.url.host, "partner.example")`.
- **It finds nothing.** The recording may lack what the rule looks at, such as bodies or cookies.
  See [Problems during a scan](../problems/scans.md#a-rule-does-not-match-and-should).
- **The recording has no pages.** Then `isThirdParty` is [missing](../rules/missing.md). Use
  `not in_domain(request.url.host, "shop.example")` with your own domain.

A match is a reason to look, not a proof. And no match does not mean that all is well: a recording
only has what happened while somebody was recording.
