import { Form, Link } from '@inertiajs/react';
import AccountField from '@/components/AccountField';
import { Button } from '@/components/ui/button';
import JournalLayout, { type Journal } from '@/layouts/JournalLayout';

type Issue = {
    id: number;
    issue_title: string;
    volume_number: number;
    issue_number: number;
    description: string;
    status: string;
    publication_date: string | null;
    doi: string | null;
    theme: string | null;
    editorial_note: string | null;
};

type Manuscript = { id: number; title: string; status: string };

export default function ManageIssue({
    journal,
    issue,
    available,
    assigned,
}: {
    journal: Journal;
    issue: Issue | null;
    available: Manuscript[];
    assigned: Manuscript[];
}) {
    const title = issue ? 'Edit issue' : 'Create issue';
    const path = issue ? `/editor/issues/${issue.id}` : '/editor/issues';

    return (
        <JournalLayout journal={journal} title={title}>
            <Link href="/editor/issues" className="text-sm underline">
                Manage issues
            </Link>
            <h1 className="mb-8 mt-4 font-serif text-5xl">{title}</h1>
            <Form action={path} method={issue ? 'put' : 'post'} className="grid max-w-2xl gap-5">
                {({ processing, errors }) => (
                    <>
                        <AccountField
                            name="issue_title"
                            label="Title"
                            defaultValue={issue?.issue_title}
                            error={errors.issue_title}
                        />
                        <div className="grid gap-4 sm:grid-cols-2">
                            <AccountField
                                name="volume_number"
                                label="Volume"
                                type="number"
                                required
                                min={1}
                                defaultValue={String(issue?.volume_number ?? 1)}
                                error={errors.volume_number}
                            />
                            <AccountField
                                name="issue_number"
                                label="Issue number"
                                type="number"
                                required
                                min={1}
                                defaultValue={String(issue?.issue_number ?? 1)}
                                error={errors.issue_number}
                            />
                        </div>
                        <label className="grid gap-2 text-sm">
                            Status
                            <select
                                className="rounded-md border bg-background px-3 py-2"
                                name="status"
                                defaultValue={issue?.status ?? 'draft'}
                            >
                                <option value="draft">Draft</option>
                                <option value="in_review">In review</option>
                                <option value="published">Published</option>
                                <option value="archived">Archived</option>
                            </select>
                            {errors.status && (
                                <span role="alert" className="text-destructive">
                                    {errors.status}
                                </span>
                            )}
                        </label>
                        <AccountField
                            name="publication_date"
                            label="Publication date"
                            type="date"
                            defaultValue={issue?.publication_date ?? ''}
                            error={errors.publication_date}
                        />
                        <AccountField name="doi" label="DOI" defaultValue={issue?.doi ?? ''} error={errors.doi} />
                        <AccountField
                            name="theme"
                            label="Theme"
                            defaultValue={issue?.theme ?? ''}
                            error={errors.theme}
                        />
                        <label className="grid gap-2 text-sm">
                            Description
                            <textarea
                                name="description"
                                className="rounded-md border bg-background p-3"
                                rows={4}
                                defaultValue={issue?.description ?? ''}
                            />
                        </label>
                        <label className="grid gap-2 text-sm">
                            Editorial note
                            <textarea
                                name="editorial_note"
                                className="rounded-md border bg-background p-3"
                                rows={4}
                                defaultValue={issue?.editorial_note ?? ''}
                            />
                        </label>
                        <Button type="submit" disabled={processing} className="w-fit">
                            Save issue
                        </Button>
                    </>
                )}
            </Form>
            {issue && (
                <div className="mt-10 grid max-w-2xl gap-6 border-t pt-8">
                    <h2 className="font-serif text-3xl">Assigned manuscripts</h2>
                    {assigned.length === 0 && <p className="text-muted-foreground">No manuscripts assigned.</p>}
                    {assigned.map((article) => (
                        <div className="flex items-center justify-between gap-3" key={article.id}>
                            <Link href={`/editor/manuscripts/${article.id}`} className="underline">
                                {article.title}
                            </Link>
                            <Form action={`${path}/manuscripts/${article.id}`} method="delete">
                                <Button type="submit" variant="outline" size="sm">
                                    Unassign
                                </Button>
                            </Form>
                        </div>
                    ))}
                    {available.length > 0 && (
                        <Form action={`${path}/assign-manuscripts`} method="post" className="grid gap-4">
                            {({ processing, errors }) => (
                                <>
                                    <fieldset className="grid gap-3 rounded-md border p-4">
                                        <legend className="px-2 font-semibold">Available manuscripts</legend>
                                        {available.map((article) => (
                                            <label key={article.id} className="flex items-center gap-2 text-sm">
                                                <input type="checkbox" name="manuscript_ids[]" value={article.id} />{' '}
                                                {article.title}
                                            </label>
                                        ))}
                                        {errors.manuscript_ids && (
                                            <span className="text-destructive" role="alert">
                                                {errors.manuscript_ids}
                                            </span>
                                        )}
                                    </fieldset>
                                    <Button type="submit" disabled={processing} className="w-fit">
                                        Assign manuscripts
                                    </Button>
                                </>
                            )}
                        </Form>
                    )}
                </div>
            )}
        </JournalLayout>
    );
}
