import { Form, Link } from '@inertiajs/react';
import { Button } from '@/components/ui/button';
import JournalLayout, { type Journal } from '@/layouts/JournalLayout';
import { AttachmentField, MessageField, MessageFiles } from './StageDiscussions';

export default function ReviewConversation({
    journal,
    title,
    round,
    canReply,
    path,
    back,
    messages,
    attachments,
    page,
    lastPage,
}: {
    journal: Journal;
    title: string;
    round: number;
    canReply: boolean;
    path: string;
    back: string;
    messages: { id: number; name: string; body: string; created_at: string | null }[];
    attachments: { id: number; message_id: number; name: string }[];
    page: number;
    lastPage: number;
}) {
    return (
        <JournalLayout journal={journal} title="Review discussion">
            <article className="grid max-w-3xl gap-5">
                <Link href={back} className="w-fit text-sm underline">
                    Back to review
                </Link>
                <div>
                    <h1 className="font-serif text-4xl">Review discussion</h1>
                    <p className="mt-2 text-muted-foreground">
                        {title} · Round {round}
                    </p>
                </div>
                {page < lastPage && (
                    <Link className="w-fit underline" href={`${path}?page=${page + 1}`}>
                        Older messages
                    </Link>
                )}
                {messages.length > 0 ? (
                    <ol className="grid gap-3">
                        {messages.map((message) => (
                            <li key={message.id} className="grid gap-2 rounded-lg border p-4">
                                <div className="flex flex-wrap justify-between gap-2 text-sm">
                                    <strong>{message.name}</strong>
                                    {message.created_at && (
                                        <time dateTime={message.created_at}>{message.created_at.slice(0, 10)}</time>
                                    )}
                                </div>
                                <p className="wrap-break-word whitespace-pre-wrap text-sm">{message.body}</p>
                                <MessageFiles
                                    path={path}
                                    files={attachments.filter((file) => file.message_id === message.id)}
                                />
                            </li>
                        ))}
                    </ol>
                ) : (
                    <p className="text-sm text-muted-foreground">No messages yet.</p>
                )}
                {page > 1 && (
                    <Link className="w-fit underline" href={`${path}?page=${page - 1}`}>
                        Newer messages
                    </Link>
                )}
                {canReply ? (
                    <Form action={path} method="post" resetOnSuccess className="grid gap-3 border-t pt-4">
                        {({ errors, processing }) => (
                            <>
                                <MessageField label="Message" error={errors.body} />
                                <AttachmentField error={errors.attachments} />
                                <Button type="submit" className="w-fit" disabled={processing}>
                                    Post message
                                </Button>
                            </>
                        )}
                    </Form>
                ) : (
                    <p className="text-sm text-muted-foreground">This conversation is closed.</p>
                )}
            </article>
        </JournalLayout>
    );
}
