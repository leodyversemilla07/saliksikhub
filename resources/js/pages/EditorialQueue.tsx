import { Link } from '@inertiajs/react';
import { Badge } from '@/components/ui/badge';
import { Card, CardHeader, CardTitle } from '@/components/ui/card';
import JournalLayout, { PageNavigation, type Journal } from '@/layouts/JournalLayout';

export default function EditorialQueue({
    journal,
    manuscripts,
    page,
    lastPage,
}: {
    journal: Journal;
    manuscripts: { id: number; title: string; status: string }[];
    page: number;
    lastPage: number;
}) {
    return (
        <JournalLayout journal={journal} title="Editorial manuscripts">
            <div className="mb-8 flex flex-wrap items-center justify-between gap-4">
                <h1 className="font-serif text-5xl">Editorial manuscripts</h1>
                <div className="flex gap-4 text-sm">
                    <Link className="underline" href="/editor/issues">
                        Manage issues
                    </Link>
                    <Link className="underline" href="/statistics">
                        Usage reports
                    </Link>
                </div>
            </div>
            {!manuscripts.length && <p className="text-muted-foreground">No manuscripts on this page.</p>}
            <div className="grid gap-4">
                {manuscripts.map((item) => (
                    <Card key={item.id}>
                        <CardHeader className="flex flex-wrap items-center justify-between gap-4">
                            <CardTitle>
                                <Link className="hover:underline" href={`/editor/manuscripts/${item.id}`}>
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
            <PageNavigation page={page} lastPage={lastPage} url={(next) => `/editor/manuscripts?page=${next}`} />
        </JournalLayout>
    );
}
