# Security Policy

Vulpes Engine is pre-alpha software. There are no supported releases yet;
security fixes land on the `main` branch.

## Reporting a vulnerability

Please **do not open a public issue** for security problems.

Report vulnerabilities privately through GitHub's **private
vulnerability reporting**: open the repository's **Security** tab and
choose **Report a vulnerability**. Include:

- what is affected and how to reproduce it,
- the impact you expect,
- any suggested fix.

You will receive an acknowledgement as soon as the maintainer is able to
review it. Please allow time for a fix before public disclosure.

## Scope notes

- Vulpes applications collect no telemetry and make no network requests
  in Stage 1.
- Projects are plain files on disk; opening a project from an untrusted
  source should never execute code. Reports showing otherwise are in
  scope.
