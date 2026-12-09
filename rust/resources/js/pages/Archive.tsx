import { Link } from '@inertiajs/react';
import { IssueLabel, type Issue } from '@/components/publications';
import { Card, CardContent, CardHeader, CardTitle } from '@/components/ui/card';
import JournalLayout, { PageNavigation, type Journal } from '@/layouts/JournalLayout';

export default function Archive({
    journal,
    issues,
    page,
    lastPage,
}: {
    journal: Journal;
    issues: Issue[];
    page: number;
    lastPage: number;
}) {
    return (
        <JournalLayout journal={journal} title="Archives">
            <h1 className="mb-8 font-serif text-5xl">Archives</h1>
            {!issues.length && <p className="text-muted-foreground">No published issues on this page.</p>}
            <div className="grid max-w-3xl gap-4">
                {issues.map((issue) => (
                    <Card key={issue.id}>
                        <CardHeader>
                            <CardTitle>
                                {issue.slug ? (
                                    <Link
                                        className="hover:underline"
                                        href={`/issues/${encodeURIComponent(issue.slug)}`}
                                    >
                                        {issue.issue_title}
                                    </Link>
                                ) : (
                                    issue.issue_title
                                )}
                            </CardTitle>
                        </CardHeader>
                        <CardContent className="text-muted-foreground">
                            <IssueLabel issue={issue} />
                        </CardContent>
                    </Card>
                ))}
            </div>
            <PageNavigation page={page} lastPage={lastPage} url={(next) => `/archives?page=${next}`} />
        </JournalLayout>
    );
}
