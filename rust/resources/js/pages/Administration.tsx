import { Form, Link } from '@inertiajs/react';
import { Button, buttonVariants } from '@/components/ui/button';
import { Card, CardContent, CardHeader, CardTitle } from '@/components/ui/card';
import JournalLayout, { type Journal } from '@/layouts/JournalLayout';

export default function Administration({ journals, journal }: { journals: Journal[]; journal: Journal | null }) {
    return (
        <JournalLayout journal={journal} title="Journal administration">
            <Link href="/dashboard" className="text-sm underline">
                Dashboard
            </Link>
            <h1 className="mb-8 mt-4 font-serif text-5xl">Journal administration</h1>
            {!journals.length && <p className="text-muted-foreground">No journals are available to manage.</p>}
            <div className="grid gap-4 sm:grid-cols-2">
                {journals.map((item) => (
                    <Card key={item.id}>
                        <CardHeader>
                            <CardTitle>{item.name}</CardTitle>
                            <p className="text-sm text-muted-foreground">{item.institution}</p>
                        </CardHeader>
                        <CardContent className="flex flex-wrap items-center gap-3">
                            <Link
                                className={buttonVariants({ variant: 'outline' })}
                                href={`/admin/journals/${item.id}/cms/pages`}
                            >
                                CMS pages
                            </Link>
                            {journal?.id === item.id ? (
                                <>
                                    <Link
                                        className={buttonVariants({ variant: 'outline' })}
                                        href="/admin/announcements"
                                    >
                                        Announcements
                                    </Link>
                                    <Link
                                        className={buttonVariants({ variant: 'outline' })}
                                        href="/admin/journal-users"
                                    >
                                        Journal members
                                    </Link>
                                </>
                            ) : (
                                <Form action={`/admin/journals/${item.id}/select`} method="post">
                                    {({ processing }) => (
                                        <Button type="submit" disabled={processing}>
                                            Select journal
                                        </Button>
                                    )}
                                </Form>
                            )}
                        </CardContent>
                    </Card>
                ))}
            </div>
        </JournalLayout>
    );
}
