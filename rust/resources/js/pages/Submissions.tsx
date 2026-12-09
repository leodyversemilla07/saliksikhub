import { Link } from '@inertiajs/react';
import { Badge } from '@/components/ui/badge';
import { buttonVariants } from '@/components/ui/button';
import { Card, CardHeader, CardTitle } from '@/components/ui/card';
import JournalLayout, { PageNavigation, type Journal } from '@/layouts/JournalLayout';

type Submission = { id: number; title: string; status: string; submission_date: string | null };

export default function Submissions({
    journal,
    submissions,
    page,
    lastPage,
}: {
    journal: Journal;
    submissions: Submission[];
    page: number;
    lastPage: number;
}) {
    return (
        <JournalLayout journal={journal} title="My submissions">
            <div className="mb-8 flex flex-wrap items-center justify-between gap-4">
                <h1 className="font-serif text-5xl">My submissions</h1>
                <Link href="/author/manuscripts/create" className={buttonVariants()}>
                    New submission
                </Link>
            </div>
            {!submissions.length && <p className="text-muted-foreground">No submissions on this page.</p>}
            <div className="grid gap-4">
                {submissions.map((item) => (
                    <Card key={item.id}>
                        <CardHeader className="flex flex-wrap items-center justify-between gap-4">
                            <CardTitle>
                                <Link className="hover:underline" href={`/author/manuscripts/${item.id}`}>
                                    {item.title}
                                </Link>
                            </CardTitle>
                            <Badge variant="secondary" className="capitalize">
                                {item.status.replaceAll('_', ' ')}
                            </Badge>
                        </CardHeader>
                    </Card>
                ))}
            </div>
            <PageNavigation page={page} lastPage={lastPage} url={(next) => `/author/manuscripts/index?page=${next}`} />
        </JournalLayout>
    );
}
