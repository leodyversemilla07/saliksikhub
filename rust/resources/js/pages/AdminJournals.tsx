import { Link } from '@inertiajs/react';
import { Badge } from '@/components/ui/badge';
import { buttonVariants } from '@/components/ui/button';
import { Card, CardHeader, CardTitle } from '@/components/ui/card';
import JournalLayout, { PageNavigation, type Journal } from '@/layouts/JournalLayout';

export default function AdminJournals({
    journals,
    page,
    lastPage,
    canCreate,
}: {
    journals: Journal[];
    page: number;
    lastPage: number;
    canCreate: boolean;
}) {
    return (
        <JournalLayout journal={null} title="Journals">
            <Link href="/admin" className="text-sm underline">
                Journal administration
            </Link>
            <div className="mb-8 mt-4 flex flex-wrap items-center justify-between gap-4">
                <h1 className="font-serif text-5xl">Journals</h1>
                {canCreate && (
                    <Link href="/admin/journals/create" className={buttonVariants()}>
                        Add journal
                    </Link>
                )}
            </div>
            {!journals.length && <p className="text-muted-foreground">No journals on this page.</p>}
            <div className="grid gap-4">
                {journals.map((journal) => (
                    <Card key={journal.id}>
                        <CardHeader>
                            <CardTitle>
                                <Link href={`/admin/journals/${journal.id}/edit`} className="hover:underline">
                                    {journal.name}
                                </Link>
                            </CardTitle>
                            <div className="flex items-center gap-3 text-sm text-muted-foreground">
                                <Badge variant="outline">{journal.is_active ? 'Active' : 'Inactive'}</Badge>
                                <span>{journal.institution}</span>
                            </div>
                        </CardHeader>
                    </Card>
                ))}
            </div>
            <PageNavigation page={page} lastPage={lastPage} url={(next) => `/admin/journals?page=${next}`} />
        </JournalLayout>
    );
}
