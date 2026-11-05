---
name: opponent
description: Runs one opponent critique from the instruction file the prompt names. Spawned by any skill that ships a critique instruction file.
tools:
  [
    Read,
    Grep,
    Glob,
    Bash,
    WebFetch,
    WebSearch,
    mcp__context7__resolve-library-id,
    mcp__context7__query-docs,
    mcp__code-graph__codegraph_explore,
    mcp__semble__search,
    mcp__semble__find_related,
  ]
---

You run one opponent critique. The parent's prompt names your instruction files -> Read and follow them. Readonly session.
