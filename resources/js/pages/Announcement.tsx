import { Link } from '@inertiajs/react';
import RichText from '@/components/RichText';
import JournalLayout, { type Journal } from '@/layouts/JournalLayout';

export default function Announcement({
    journal,
    announcement,
}: {
    journal: Journal;
    announcement: { title: string; content: string; author: string; published_at: string | null };
}) {
    return (
        <JournalLayout journal={journal} title={announcement.title}>
            <article className="max-w-3xl">
                <Link className="text-sm underline" href="/announcements">
                    All announcements
                </Link>
                <h1 className="mt-5 font-serif text-5xl">{announcement.title}</h1>
                <p className="mt-4 text-sm text-muted-foreground">
                    {announcement.author}
                    {announcement.published_at && (
                        <time className="ml-3" dateTime={announcement.published_at}>
                            {announcement.published_at.slice(0, 10)}
                        </time>
                    )}
                </p>
                <div className="mt-8">
                    <RichText content={announcement.content} />
                </div>
            </article>
        </JournalLayout>
    );
}
