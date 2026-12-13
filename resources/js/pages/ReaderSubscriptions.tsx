import { Form, Link } from '@inertiajs/react';
import { Badge } from '@/components/ui/badge';
import { Button } from '@/components/ui/button';
import { Card, CardContent, CardHeader, CardTitle } from '@/components/ui/card';
import JournalLayout, { PageNavigation } from '@/layouts/JournalLayout';

type Term = {
    id: number;
    journal_id: number | null;
    renewal_journal_id: number | null;
    journal_name: string | null;
    plan: string;
    date_start: string;
    date_end: string;
    status: string;
};

function displayStatus(term: Term, today: string) {
    if (term.status !== 'active') return term.status;
    if (term.date_end < today) return 'Expired';
    if (term.date_start > today) return 'Scheduled';
    return 'Active';
}

export default function ReaderSubscriptions({
    terms,
    pending,
    today,
    page,
    lastPage,
}: {
    terms: Term[];
    pending: { id: number; name: string }[];
    today: string;
    page: number;
    lastPage: number;
}) {
    return (
        <JournalLayout journal={null} title="My subscriptions">
            <div className="flex flex-wrap gap-4 text-sm">
                <Link href="/dashboard" className="underline">
                    Dashboard
                </Link>
                <Link href="/payments" className="underline">
                    Payment history
                </Link>
            </div>
            <h1 className="mb-8 mt-4 font-serif text-5xl">My subscriptions</h1>
            {pending.length > 0 && (
                <ul className="mb-6 grid gap-2 text-sm">
                    {pending.map((journal) => (
                        <li key={journal.id}>
                            <Link className="underline" href={`/journals/${journal.id}/subscriptions`}>
                                Resume checkout for {journal.name}
                            </Link>
                        </li>
                    ))}
                </ul>
            )}
            {terms.length === 0 && <p className="text-muted-foreground">No subscription terms on this page.</p>}
            <div className="grid gap-4 sm:grid-cols-2">
                {terms.map((term) => (
                    <Card key={term.id}>
                        <CardHeader>
                            <CardTitle>{term.journal_name ?? 'Unassigned journal'}</CardTitle>
                            <p className="text-sm text-muted-foreground">{term.plan}</p>
                        </CardHeader>
                        <CardContent className="grid gap-3 text-sm">
                            <p>
                                {term.date_start} to {term.date_end} (UTC)
                            </p>
                            <Badge className="w-fit capitalize" variant="secondary">
                                {displayStatus(term, today)}
                            </Badge>
                            {term.renewal_journal_id !== null && (
                                <Form
                                    method="delete"
                                    action={`/my/subscriptions/${term.renewal_journal_id}/auto-renewal`}
                                >
                                    {({ processing }) => (
                                        <Button type="submit" variant="outline" size="sm" disabled={processing}>
                                            Turn off automatic renewal
                                        </Button>
                                    )}
                                </Form>
                            )}
                            {term.journal_id !== null && (
                                <Link className="underline" href={`/journals/${term.journal_id}/subscriptions`}>
                                    View journal plans
                                </Link>
                            )}
                        </CardContent>
                    </Card>
                ))}
            </div>
            <PageNavigation page={page} lastPage={lastPage} url={(next) => `/my/subscriptions?page=${next}`} />
        </JournalLayout>
    );
}
