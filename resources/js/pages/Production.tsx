import { Form, Link } from '@inertiajs/react';
import { useState } from 'react';
import AccountField from '@/components/AccountField';
import { Badge } from '@/components/ui/badge';
import { Button } from '@/components/ui/button';
import JournalLayout, { type Journal } from '@/layouts/JournalLayout';

export default function Production({
    journal,
    manuscript,
    scheduled,
    today,
}: {
    journal: Journal;
    manuscript: { id: number; title: string; status: string };
    scheduled: string | null;
    today: string;
}) {
    const path = `/editor/manuscripts/${manuscript.id}`;
    const [publicationDate, setPublicationDate] = useState('');
    return (
        <JournalLayout journal={journal} title="Publication preparation">
            <Link href={path} className="text-sm underline">
                {manuscript.title}
            </Link>
            <h1 className="mb-4 mt-4 font-serif text-5xl">Publication preparation</h1>
            <Badge className="capitalize" variant="secondary">
                {manuscript.status.replaceAll('_', ' ')}
            </Badge>
            {manuscript.status === 'accepted' && (
                <Form action={`${path}/start-copyediting`} method="post" className="mt-8">
                    {({ processing }) => (
                        <Button type="submit" disabled={processing}>
                            Start copyediting
                        </Button>
                    )}
                </Form>
            )}
            {manuscript.status === 'in_copyediting' && (
                <Form action={`${path}/upload-finalized`} method="post" className="mt-8 grid max-w-xl gap-5">
                    {({ errors, processing }) => (
                        <>
                            <AccountField
                                name="manuscript_file"
                                label="Finalized PDF (up to 20 MB)"
                                type="file"
                                accept=".pdf"
                                required
                                error={errors.manuscript_file}
                            />
                            <Button type="submit" disabled={processing} className="w-fit">
                                Send proof to author
                            </Button>
                        </>
                    )}
                </Form>
            )}
            {manuscript.status === 'awaiting_author_approval' && (
                <p className="mt-6 text-muted-foreground">The author must approve the proof before publication.</p>
            )}
            {manuscript.status === 'ready_for_publication' && (
                <p className="mt-6 text-sm">
                    <Link href={`${path}/versions`} className="underline">
                        Manage publication versions and galleys
                    </Link>
                </p>
            )}
            {scheduled && (
                <p className="mt-4 text-sm" role="status">
                    Scheduled for {scheduled} (UTC).
                </p>
            )}
            {manuscript.status === 'ready_for_publication' && !scheduled && (
                <Form action={`${path}/prepare-publication`} method="post" className="mt-8 grid max-w-xl gap-5">
                    {({ errors, processing }) => (
                        <>
                            <AccountField name="doi" label="DOI" required error={errors.doi} />
                            <AccountField name="volume" label="Volume" required error={errors.volume} />
                            <AccountField name="issue" label="Issue" required error={errors.issue} />
                            <AccountField name="page_range" label="Page range" required error={errors.page_range} />
                            <AccountField
                                name="publication_date"
                                label="Publication date"
                                type="date"
                                required
                                error={errors.publication_date}
                                value={publicationDate}
                                onChange={(event) => setPublicationDate(event.target.value)}
                            />
                            <p className="text-sm text-muted-foreground">A future date schedules the release in UTC.</p>
                            {errors.galleys && (
                                <p className="text-sm text-destructive" role="alert">
                                    {errors.galleys}
                                </p>
                            )}
                            <Button type="submit" disabled={processing} className="w-fit">
                                {publicationDate > today ? 'Schedule manuscript' : 'Publish manuscript'}
                            </Button>
                        </>
                    )}
                </Form>
            )}
        </JournalLayout>
    );
}
