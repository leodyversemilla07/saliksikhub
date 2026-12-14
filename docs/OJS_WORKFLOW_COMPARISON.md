# OJS 3.5 workflow and SaliksikHub

This comparison uses the PKP role guides, their interface screenshots, and the OJS 3.5.0-7 source tag. The SaliksikHub observations come from the current Laravel for Rust handlers, React pages, and feature tests. [OJS 3.5 guides](https://github.com/pkp/pkp-docs/blob/89bb88ada734d294d213156b08737c4909f88171/learning-ojs/index.md) · [OJS 3.5.0-7](https://github.com/pkp/ojs/tree/3_5_0-7)

## The workflow to follow

OJS organizes editorial work into **Submission**, **Review**, **Copyediting**, and **Production**. A separate **Publication** menu manages the public version, metadata, contributors, galleys, and issue placement. Editors see queues and assignments, while authors and reviewers see their own tasks. A submission record keeps stage files, discussions, participants, and decisions together. [PKP Editorial Dashboard](https://github.com/pkp/pkp-docs/blob/89bb88ada734d294d213156b08737c4909f88171/learning-ojs/editorial-workflow/en/dashboard.md)

```mermaid
flowchart LR
    A[Author submits] --> B[Editorial screening]
    B -->|Send to review| C[Peer review]
    B -->|Desk acceptance| E[Copyediting]
    B -->|Decline| X[Closed]
    C -->|Request changes| D[Author submits revisions]
    D --> C
    C -->|Accept| E
    C -->|Decline| X
    E --> F[Production and proofing]
    F --> G[Schedule or publish]
    G --> H[Reader access and indexing]
    H --> I[Correction or retraction]
```

## Coverage and gaps

| Area | SaliksikHub today | Work for parity |
| --- | --- | --- |
| Journal setup | First-run setup, journal memberships, branding, CMS, menus, announcements, review modes, and reusable review forms | Journal-configurable submission sections, checklists, and email templates |
| Author submission | A single form sends title, author text, abstract, keywords, and one DOCX file | A resumable submission wizard, structured contributors, consent and disclosure fields, and multiple categorized uploads |
| Editorial intake | A journal-scoped queue, screening scores, editorial decisions, and stage discussions with selected editors, optional author participation, and private attachments | Assignment per manuscript, stage and task filters, and desk decision reasons |
| Peer review | Journals choose double-anonymous, single-anonymous, or open review. Editors choose round files and forms, update deadlines, send reminders, and cancel or replace assignments. Reviewers and editors can exchange messages and attachments in an assignment-scoped discussion. | Per-assignment review modes and forms, more question types, and reusable invitation messages |
| Revision loop | Author revisions return to Review. Editors can accept the revision or open a new round with the revised file. Completed reports keep their original round file. Authors and editors can discuss revisions and share attachments in threads. | Point-by-point response files |
| Copyediting | Journal managers assign a copyeditor. The copyeditor keeps draft and final files, exchanges queries with the author, and selects a final file for production. | Copyediting task queues and deadlines |
| Production and proofs | Production starts from a submitted copyedit. Authors can request corrections and approve the latest PDF. Publication supports versioned PDF, HTML, XML, ebook, and external galleys. | Assign a layout editor and preview the full article as readers will see it |
| Publication and issues | Article metadata, access controls, scheduled article releases, publication dates for public issue visibility, correction drafts, retractions, and manuscript assignment | Issue table-of-contents ordering, full issue preview, issue-level galleys, and a coordinated release of the issue and its articles |
| Readers and post-publication | Current issue, archives, search, article pages, subscriptions, DOI deposits, metadata exports, and usage reporting | Test the completed editorial workflow through public access, version visibility, indexing, and usage records |

Stage-specific discussions, participants, notifications, and activity history connect these areas. Editors can filter discussions by stage, select journal editors for a thread, and include the submitting author. Journal managers retain oversight. Notifications and private attachment downloads follow thread access. Review rounds preserve their files and question prompts once opened. Editors prepare the anonymized copy and check supplements before upload. [PKP Editorial discussions](https://github.com/pkp/pkp-docs/blob/89bb88ada734d294d213156b08737c4909f88171/learning-ojs/editorial-workflow/en/dashboard.md#discussions) · [PKP Review stage](https://github.com/pkp/pkp-docs/blob/89bb88ada734d294d213156b08737c4909f88171/learning-ojs/editorial-workflow/en/review.md)

## Interface direction

- Organize manuscript work in one workspace with persistent title, submission ID, status, and navigation. The first implementation connects the existing editor screens and keeps their current routes and permissions.
- Give the editorial queue views for assigned work, submissions needing an editor, reviews due, copyediting, production, and scheduled releases. Each row should name the next action, the person responsible, and the relevant due date when those values are known.
- Keep the manuscript work area focused on files and conversations. Place the primary action next to the stage information, with participants and activity available from the same workspace. Collapse the layout to a single column on narrow screens.
- Give authors and reviewers shorter views centered on their current task and history. Use readable status text, keyboard-accessible controls, and explicit publication checks. Apply SaliksikHub’s typography and shadcn components across the experience.

## Implementation order

1. Extend the shared workspace with real assignments, stage and deadline filters, and an activity record. Use manuscript- and stage-scoped authorization for editorial participants and private messages.
2. Build the author submission wizard with saved drafts, contributors, categorized files, and a final validation step. Preserve stable manuscript IDs and existing submissions.
3. Add per-assignment review modes and forms, plus reusable invitation messages.
4. Add copyediting and production task queues and layout editor assignments. Use the existing version and galley workflow for release, then add issue preview and coordinated publication.
5. Exercise one manuscript from draft to public issue and correction. Verify that participants see the right files and comments, drafts stay private, the public article and galleys appear at release, and published content reaches search and metadata exports.
