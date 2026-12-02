# Forge RFCs

This directory contains Request for Comments (RFC) documents that describe the design decisions behind Forge.

RFCs explain **why** things work the way they do — not just what they do. They serve as a historical record of design intent and as a guide for future contributors.

## How to Submit an RFC

1. Copy the template below into a new file: `rfcs/NNNN-short-title.md`
2. Fill in the sections
3. Open a pull request

## RFC Template

```markdown
# RFC NNNN: Title

- **Status:** draft | accepted | implemented | rejected
- **Author:** Your Name
- **Date:** YYYY-MM-DD

## Summary

One paragraph explaining the proposal.

## Motivation

Why is this change needed? What problem does it solve?

## Design

How does it work? Include syntax examples, API signatures, and behavior descriptions.

## Alternatives Considered

What other approaches were evaluated? Why were they rejected?

## Implementation Notes

How should this be implemented? What files need to change?
```

## Index

| RFC                               | Title                               | Status      |
| --------------------------------- | ----------------------------------- | ----------- |
| [0001](0001-language-vision.md)   | Language Vision and Core Principles | Implemented |
| [0002](0002-http-as-primitive.md) | HTTP as a Language Primitive        | Implemented |
| [0003](0003-dual-syntax.md)       | Dual Syntax: Classic and Natural    | Implemented |
| [0004](0004-errors-as-values.md)  | Errors as Values                    | Implemented |
| [0007](0007-package-registry.md)  | Package Registry: Sparse Index      | Implemented |
| [0008](0008-edition-2027.md)      | Edition 2027: One Way, Checked      | Accepted    |
| [0009](0009-contracts-and-effects.md) | Contracts and Effects            | Accepted    |
