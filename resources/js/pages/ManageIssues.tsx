import { Link } from '@inertiajs/react';
import { buttonVariants } from '@/components/ui/button';
import { Card, CardHeader, CardTitle } from '@/components/ui/card';
import JournalLayout, { PageNavigation, type Journal } from '@/layouts/JournalLayout';

export default function ManageIssues({
    journal,
    issues,
    page,
    lastPage,
}: {
    journal: Journal;
    issues: { id: number; issue_title: string; volume_number: number; issue_number: number; status: string }[];
    page: number;
    lastPage: number;
}) {
    return (
        <JournalLayout journal={journal} title="Manage issues">
            <div className="mb-8 flex flex-wrap items-center justify-between gap-4">
                <h1 className="font-serif text-5xl">Manage issues</h1>
                <Link href="/editor/issues/create" className={buttonVariants()}>
                    Create issue
                </Link>
            </div>
            {!issues.length && <p className="text-muted-foreground">No issues on this page.</p>}
            <div className="grid gap-4">
                {issues.map((issue) => (
                    <Card key={issue.id}>
                        <CardHeader>
                            <CardTitle>
                                <Link className="hover:underline" href={`/editor/issues/${issue.id}`}>
                                    {issue.issue_title}
                                </Link>
                            </CardTitle>
                            <p className="text-sm text-muted-foreground">
                                Vol. {issue.volume_number}, No. {issue.issue_number} ·{' '}
                                {issue.status.replaceAll('_', ' ')}
                            </p>
                        </CardHeader>
                    </Card>
                ))}
            </div>
            <PageNavigation page={page} lastPage={lastPage} url={(next) => `/editor/issues?page=${next}`} />
        </JournalLayout>
    );
}
