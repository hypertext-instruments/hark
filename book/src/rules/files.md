# Rules in several files

A few rules fit in one file. When there are more, or when several people write them, split them up
and join them with `include`.

## A layout that works

```text
rules/
├── all.hark        everything, for a scan
├── common.hark     what the others share
├── secrets.hark    rules about one subject
└── speed.hark      rules about another
```

[common.hark](../examples/rules/common.hark) has the settings, constants and private rules:

```hark,file
{{#include ../examples/rules/common.hark}}
```

[secrets.hark](../examples/rules/secrets.hark) and [speed.hark](../examples/rules/speed.hark)
include it, and use its names as if they were their own:

```hark,file
{{#include ../examples/rules/secrets.hark}}
```

```hark,file
{{#include ../examples/rules/speed.hark}}
```

[all.hark](../examples/rules/all.hark) only includes the others:

```hark,file
{{#include ../examples/rules/all.hark}}
```

Now you can run everything, or one subject:

```console
$ hark scan rules/all.hark shop.har
{"rule":"token_to_others","scope":"entry","tags":["secret"],"meta":{},"entries":[4],"matches":[]}
{"rule":"our_server_is_slow","scope":"entry","tags":["performance"],"meta":{},"entries":[5],"matches":[]}
```

```console
$ hark scan rules/speed.hark shop.har
{"rule":"our_server_is_slow","scope":"entry","tags":["performance"],"meta":{},"entries":[5],"matches":[]}
```

The second works because `speed.hark` includes what it needs. For the same reason, `hark check` and
your editor can look at it alone.

## How `include` works

- The path is relative to the file that has the `include`, not to where you run `hark`.
- A file is inserted once. Here `common.hark` is included twice, and that does no harm.
- A name must be defined before it is used, so put every `include` at the top.
- An included file can include others, up to 16 deep.
- Only files on your computer can be included, not web addresses.

## One set of names

All files share their names, as if they were one file. There are no modules or namespaces, so two
rules cannot have the same name even if they are in different files. Constants and settings count
too.

With many rules, begin the names with the subject, such as `secret_in_url` and `cookie_not_secure`.
The name is also what a report shows, so it should make sense there without the file.

> **A `global` rule applies to all files.** One that is meant for `speed.hark` also silences the
> rules in `secrets.hark` when `all.hark` includes both. Leave `global` rules out of files that
> others include, or put them in the file that you scan with.

## Settings

What differs between two people who use the rules is a setting, and not a constant. Declare it with
`external` and a type, and give it a value for when nothing is set:

```hark
external list OWN_DOMAINS = ["shop.example"]
external number SLOW = 1s
external bool STRICT = false

rule slow_request : performance {
  condition:
    in_domain(request.url.host, OWN_DOMAINS) and
    (time > SLOW or (STRICT and time > 200ms))
}
```

The types are `string`, `number`, `bool` and `list`. The person who scans
[sets the value](../cli/scan.md#setting-values), and does not have to change your file:

```console
$ hark scan -d OWN_DOMAINS=shop.example,example.net rules/all.hark shop.har
{"rule":"our_server_is_slow","scope":"entry","tags":["performance"],"meta":{},"entries":[5],"matches":[]}
```

`stats.example.net` now counts as our own, so the rule about tokens has nothing to say.

If you leave out the value after `=`, a scan without one goes on, and the setting is
[missing](missing.md). Rules that need it do not match, and nothing says why. So give each setting a
value if you can.

## Sharing rules

- **Tags** let others choose, since they are in the report:
  `jq -c 'select(.tags | index("secret"))'` shows only the secrets.
- **`meta`** is the place for a description, a severity and an author.
- **`hark check` and `hark fmt --check`** in [continuous integration](../cli/check.md) keep the
  files valid and in the same layout. Check `all.hark` too, which finds names that are used twice.

You may see `import` in the [specification](../specification.md#file-level-declarations). It is for
programs that embed HARK and add functions of their own. The `hark` command has none, so `import` is
always an error there.
