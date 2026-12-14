import { Form, Link } from '@inertiajs/react';
import { Paperclip } from 'lucide-react';
import AccountField from '@/components/AccountField';
import { Badge } from '@/components/ui/badge';
import { Button } from '@/components/ui/button';
import EditorialWorkspace, { type EditorialSubmission } from '@/layouts/EditorialWorkspace';
import JournalLayout, { type Journal } from '@/layouts/JournalLayout';

const labels = {
    submission: 'Submission',
    review: 'Peer review',
    copyediting: 'Copyediting',
    production: 'Production',
};
type Stage = keyof typeof labels;
type Discussion = {
    id: number;
    stage: Stage;
    audience: 'editorial' | 'shared';
    restricted: boolean;
    subject: string;
    updated_at: string | null;
};
type Message = { id: number; name: string; sender_role: string; body: string; created_at: string | null };
type Attachment = { id: number; message_id: number; name: string };
type Participant = { id: number; name: string };

export default function StageDiscussions({
    journal,
    manuscript,
    editorial,
    base,
    discussion,
    discussions = [],
    stages = [],
    selectedStage = null,
    suggestedParticipant = null,
    messages = [],
    attachments = [],
    participantChoices = [],
    selectedParticipants = [],
    canManage = false,
    page,
    lastPage,
}: {
    journal: Journal;
    manuscript: EditorialSubmission;
    editorial: boolean;
    base: string;
    discussion?: Discussion;
    discussions?: Discussion[];
    stages?: Stage[];
    selectedStage?: Stage | null;
    suggestedParticipant?: number | null;
    messages?: Message[];
    attachments?: Attachment[];
    participantChoices?: Participant[];
    selectedParticipants?: number[];
    canManage?: boolean;
    page: number;
    lastPage: number;
}) {
    const activePath = discussion ? `${base}/${discussion.id}` : base;
    const listPage = (number: number) => `${base}?page=${number}${selectedStage ? `&stage=${selectedStage}` : ''}`;
    const filters = [['', 'All stages'], ...Object.entries(labels)];
    const content = (
        <div className="grid max-w-3xl gap-6">
            {discussion ? (
                <>
                    <Link href={base} className="w-fit text-sm underline underline-offset-4">
                        All discussions
                    </Link>
                    <div>
                        <h3 className="wrap-break-word text-xl font-semibold">{discussion.subject}</h3>
                        <DiscussionLabels discussion={discussion} />
                    </div>
                    {canManage && (
                        <details className="rounded-lg border p-4">
                            <summary className="cursor-pointer text-sm font-medium">Manage participants</summary>
                            <Form action={`${activePath}/participants`} method="put" className="mt-4 grid gap-3">
                                {({ errors, processing, recentlySuccessful }) => (
                                    <>
                                        {!discussion.restricted && (
                                            <p className="text-sm text-muted-foreground">
                                                Saving will limit editorial access to the selected editors and journal
                                                managers.
                                            </p>
                                        )}
                                        <ParticipantPicker
                                            choices={participantChoices}
                                            selected={selectedParticipants}
                                            error={errors.participant_ids}
                                        />
                                        <div className="flex flex-wrap items-center gap-3">
                                            <Button type="submit" variant="outline" disabled={processing}>
                                                Save participants
                                            </Button>
                                            {recentlySuccessful && (
                                                <span role="status" className="text-sm">
                                                    Participants saved.
                                                </span>
                                            )}
                                        </div>
                                    </>
                                )}
                            </Form>
                        </details>
                    )}
                    {page < lastPage && (
                        <Link className="w-fit text-sm underline" href={`${activePath}?page=${page + 1}`}>
                            Older messages
                        </Link>
                    )}
                    <ol className="grid gap-3">
                        {messages.map((message) => (
                            <li key={message.id} className="grid gap-2 rounded-lg border p-4">
                                <div className="flex flex-wrap items-center justify-between gap-2 text-sm">
                                    <p className="font-medium">
                                        {message.name}{' '}
                                        <span className="font-normal capitalize text-muted-foreground">
                                            · {message.sender_role}
                                        </span>
                                    </p>
                                    {message.created_at && (
                                        <time dateTime={message.created_at} className="text-muted-foreground">
                                            {message.created_at.slice(0, 10)}
                                        </time>
                                    )}
                                </div>
                                <p className="whitespace-pre-wrap wrap-break-word text-sm">{message.body}</p>
                                <MessageFiles
                                    path={activePath}
                                    files={attachments.filter((file) => file.message_id === message.id)}
                                />
                            </li>
                        ))}
                    </ol>
                    {page > 1 && (
                        <Link className="w-fit text-sm underline" href={`${activePath}?page=${page - 1}`}>
                            Newer messages
                        </Link>
                    )}
                    <Form
                        action={`${activePath}/replies`}
                        method="post"
                        resetOnSuccess
                        className="grid gap-3 border-t pt-4"
                    >
                        {({ errors, processing }) => (
                            <>
                                <MessageField label="Reply" error={errors.body} />
                                <AttachmentField error={errors.attachments} />
                                <Button type="submit" className="w-fit" disabled={processing}>
                                    Post reply
                                </Button>
                            </>
                        )}
                    </Form>
                </>
            ) : (
                <>
                    <nav aria-label="Filter discussions by stage" className="flex flex-wrap gap-2">
                        {filters.map(([stage, label]) => (
                            <Link
                                key={stage}
                                href={stage ? `${base}?stage=${stage}` : base}
                                aria-current={(selectedStage ?? '') === stage ? 'page' : undefined}
                                className="rounded-md border px-3 py-1.5 text-sm aria-[current=page]:bg-muted"
                            >
                                {label}
                            </Link>
                        ))}
                    </nav>
                    {discussions.length > 0 ? (
                        <ul className="grid gap-3">
                            {discussions.map((thread) => (
                                <li key={thread.id} className="grid gap-1 rounded-lg border p-4">
                                    <Link
                                        href={`${base}/${thread.id}`}
                                        className="w-fit wrap-break-word font-medium hover:underline"
                                    >
                                        {thread.subject}
                                    </Link>
                                    <DiscussionLabels discussion={thread} />
                                </li>
                            ))}
                        </ul>
                    ) : (
                        <p className="text-sm text-muted-foreground">No discussions yet.</p>
                    )}
                    {lastPage > 1 && (
                        <nav aria-label="Discussion pages" className="flex gap-5 text-sm">
                            {page > 1 && (
                                <Link className="underline" href={listPage(page - 1)}>
                                    Previous page
                                </Link>
                            )}
                            {page < lastPage && (
                                <Link className="underline" href={listPage(page + 1)}>
                                    Next page
                                </Link>
                            )}
                        </nav>
                    )}
                    <Form action={base} method="post" className="grid gap-4 rounded-lg border p-4 sm:p-5">
                        {({ errors, processing }) => (
                            <>
                                <h3 className="font-semibold">Start a discussion</h3>
                                <div className="grid gap-4 sm:grid-cols-2">
                                    <label className="grid gap-2 text-sm">
                                        Workflow stage
                                        <select
                                            name="stage"
                                            defaultValue={
                                                selectedStage && stages.includes(selectedStage)
                                                    ? selectedStage
                                                    : stages.at(-1)
                                            }
                                            className="rounded-md border bg-background px-3 py-2"
                                        >
                                            {stages.map((stage) => (
                                                <option key={stage} value={stage}>
                                                    {labels[stage]}
                                                </option>
                                            ))}
                                        </select>
                                        {errors.stage && (
                                            <span role="alert" className="text-destructive">
                                                {errors.stage}
                                            </span>
                                        )}
                                    </label>
                                    {editorial ? (
                                        <label className="grid gap-2 text-sm">
                                            Visible to
                                            <select
                                                name="audience"
                                                defaultValue={selectedStage === 'copyediting' ? 'shared' : 'editorial'}
                                                className="rounded-md border bg-background px-3 py-2"
                                            >
                                                <option value="editorial">Selected editors</option>
                                                <option value="shared">Selected editors and author</option>
                                            </select>
                                        </label>
                                    ) : (
                                        <input type="hidden" name="audience" value="shared" />
                                    )}
                                </div>
                                {editorial && (
                                    <ParticipantPicker
                                        choices={participantChoices}
                                        selected={
                                            selectedStage === 'copyediting' && suggestedParticipant
                                                ? [suggestedParticipant]
                                                : []
                                        }
                                        error={errors.participant_ids}
                                    />
                                )}
                                <AccountField
                                    name="subject"
                                    label="Subject"
                                    required
                                    maxLength={160}
                                    error={errors.subject}
                                />
                                <MessageField label="Message" error={errors.body} />
                                <AttachmentField error={errors.attachments} />
                                <Button type="submit" className="w-fit" disabled={processing}>
                                    Post discussion
                                </Button>
                            </>
                        )}
                    </Form>
                </>
            )}
        </div>
    );

    if (editorial) {
        return (
            <EditorialWorkspace
                journal={journal}
                manuscript={manuscript}
                section="discussions"
                title="Stage discussions"
            >
                {content}
            </EditorialWorkspace>
        );
    }
    return (
        <JournalLayout journal={journal} title="Stage discussions">
            <Link href={`/author/manuscripts/${manuscript.id}`} className="text-sm underline underline-offset-4">
                Back to submission
            </Link>
            <h1 className="mb-3 mt-4 font-serif text-4xl">Stage discussions</h1>
            <p className="mb-6 text-muted-foreground">{manuscript.title}</p>
            {content}
        </JournalLayout>
    );
}

function DiscussionLabels({ discussion }: { discussion: Discussion }) {
    const editors = discussion.restricted ? 'Selected editors' : 'Editorial team';
    return (
        <div className="mt-1 flex flex-wrap items-center gap-2 text-xs text-muted-foreground">
            <Badge variant="outline">{labels[discussion.stage]}</Badge>
            <span>{discussion.audience === 'editorial' ? editors : `${editors} and author`}</span>
        </div>
    );
}

function ParticipantPicker({
    choices,
    selected = [],
    error,
}: {
    choices: Participant[];
    selected?: number[];
    error?: string;
}) {
    return (
        <fieldset className="grid min-w-0 gap-2 rounded-md border p-3">
            <legend className="px-1 text-sm font-medium">Editorial participants</legend>
            <p className="text-sm text-muted-foreground">
                The discussion creator and journal managers also have access.
            </p>
            {choices.length > 0 ? (
                <div className="grid max-h-48 gap-2 overflow-y-auto">
                    {choices.map((editor) => (
                        <label key={editor.id} className="flex items-start gap-2 wrap-break-word text-sm">
                            <input
                                className="mt-0.5 shrink-0"
                                type="checkbox"
                                name="participant_ids[]"
                                value={editor.id}
                                defaultChecked={selected.includes(editor.id)}
                            />
                            {editor.name}
                        </label>
                    ))}
                </div>
            ) : (
                <p className="text-sm text-muted-foreground">No other eligible editors.</p>
            )}
            {error && (
                <p role="alert" className="text-sm text-destructive">
                    {error}
                </p>
            )}
        </fieldset>
    );
}

export function AttachmentField({ error }: { error?: string }) {
    return (
        <div className="grid gap-1">
            <AccountField
                label="Attachments (optional)"
                name="attachments[]"
                type="file"
                multiple
                accept=".pdf,.docx,.png,.jpg,.jpeg"
                error={error}
            />
            <p className="text-xs text-muted-foreground">Up to 3 PDF, DOCX, PNG, or JPEG files, 10 MB each.</p>
        </div>
    );
}

export function MessageFiles({ path, files }: { path: string; files: Attachment[] }) {
    if (files.length === 0) return null;

    return (
        <ul aria-label="Message attachments" className="flex flex-wrap gap-x-4 gap-y-2 border-t pt-2 text-sm">
            {files.map((file) => (
                <li key={file.id} className="min-w-0">
                    <a
                        href={`${path}/attachments/${file.id}`}
                        className="inline-flex items-center gap-1.5 wrap-break-word underline underline-offset-4"
                    >
                        <Paperclip aria-hidden className="size-4 shrink-0" />
                        {file.name}
                    </a>
                </li>
            ))}
        </ul>
    );
}

export function MessageField({ label, error }: { label: string; error?: string }) {
    return (
        <label className="grid gap-2 text-sm">
            {label}
            <textarea
                name="body"
                required
                rows={4}
                maxLength={6000}
                className="rounded-md border bg-background p-3"
                aria-invalid={!!error}
            />
            {error && (
                <span className="text-destructive" role="alert">
                    {error}
                </span>
            )}
        </label>
    );
}
