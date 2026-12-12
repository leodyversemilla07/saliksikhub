import { Form, Link } from '@inertiajs/react';
import type { ReactNode } from 'react';
import AccountField from '@/components/AccountField';
import { Button, buttonVariants } from '@/components/ui/button';
import { Card, CardContent, CardHeader, CardTitle } from '@/components/ui/card';
import JournalLayout, { PageNavigation, type Journal } from '@/layouts/JournalLayout';

type Article = { id: number; title: string };
type Counts = { article_views: number; full_text_requests: number };

const count = new Intl.NumberFormat('en');
const monthLabel = new Intl.DateTimeFormat('en', { month: 'short', year: 'numeric', timeZone: 'UTC' });

export default function UsageReport({
    journal,
    article,
    totals,
    monthly,
    articles,
    period,
    page,
    lastPage,
}: {
    journal: Journal;
    article: Article | null;
    totals: Counts;
    monthly: Record<string, Counts>;
    articles: (Article & Counts)[];
    period: { start_date: string; end_date: string };
    page: number;
    lastPage: number;
}) {
    const path = article ? `/statistics/manuscripts/${article.id}` : '/statistics';
    const query = new URLSearchParams(period).toString();
    const months = Object.entries(monthly);

    return (
        <JournalLayout journal={journal} title="Usage reports">
            <div className="grid max-w-5xl gap-8">
                <header>
                    <Link className="text-sm underline" href={article ? `/statistics?${query}` : '/editor/manuscripts'}>
                        {article ? 'Journal usage' : 'Editorial manuscripts'}
                    </Link>
                    <h1 className="mt-4 font-serif text-4xl sm:text-5xl">
                        {article ? 'Article usage' : 'Usage reports'}
                    </h1>
                    {article && <p className="mt-2 text-lg text-muted-foreground">{article.title}</p>}
                </header>
                <Form key={query} action={path} method="get" className="flex flex-wrap items-end gap-3">
                    <AccountField
                        type="date"
                        label="Start date"
                        name="start_date"
                        defaultValue={period.start_date}
                        required
                    />
                    <AccountField
                        type="date"
                        label="End date"
                        name="end_date"
                        defaultValue={period.end_date}
                        required
                    />
                    <Button type="submit">Apply dates</Button>
                    <a className={buttonVariants({ variant: 'outline' })} href={`${path}/export?${query}`}>
                        Download CSV
                    </a>
                </Form>
                <div className="grid gap-4 sm:grid-cols-2">
                    <Total label="Article views" value={totals.article_views} />
                    <Total label="Full-text requests" value={totals.full_text_requests} />
                </div>
                <section className="grid gap-3" aria-labelledby="usage-months">
                    <h2 id="usage-months" className="font-serif text-2xl">
                        Monthly activity
                    </h2>
                    {months.length ? (
                        <UsageTable rowHeading="Month">
                            {months.map(([month, values]) => (
                                <UsageRow key={month} values={values}>
                                    {monthLabel.format(new Date(`${month}-01T00:00:00Z`))}
                                </UsageRow>
                            ))}
                        </UsageTable>
                    ) : (
                        <p className="text-sm text-muted-foreground">No activity in this date range.</p>
                    )}
                </section>
                {!article && articles.length > 0 && (
                    <section className="grid gap-3" aria-labelledby="usage-articles">
                        <h2 id="usage-articles" className="font-serif text-2xl">
                            Usage by article
                        </h2>
                        <UsageTable rowHeading="Article">
                            {articles.map((row) => (
                                <UsageRow key={row.id} values={row}>
                                    <Link className="underline" href={`/statistics/manuscripts/${row.id}?${query}`}>
                                        {row.title}
                                    </Link>
                                </UsageRow>
                            ))}
                        </UsageTable>
                        <PageNavigation
                            page={page}
                            lastPage={lastPage}
                            url={(next) => `${path}?${query}&page=${next}`}
                        />
                    </section>
                )}
            </div>
        </JournalLayout>
    );
}

function Total({ label, value }: { label: string; value: number }) {
    return (
        <Card>
            <CardHeader>
                <CardTitle className="text-sm font-medium text-muted-foreground">{label}</CardTitle>
            </CardHeader>
            <CardContent className="font-serif text-4xl tabular-nums">{count.format(value)}</CardContent>
        </Card>
    );
}

function UsageTable({ rowHeading, children }: { rowHeading: string; children: ReactNode }) {
    return (
        <div className="overflow-x-auto rounded-lg border">
            <table className="w-full min-w-sm text-sm">
                <thead className="bg-muted/50">
                    <tr>
                        <th scope="col" className="px-4 py-3 text-left">
                            {rowHeading}
                        </th>
                        <th scope="col" className="px-4 py-3 text-right">
                            Article views
                        </th>
                        <th scope="col" className="px-4 py-3 text-right">
                            Full-text requests
                        </th>
                    </tr>
                </thead>
                <tbody className="divide-y">{children}</tbody>
            </table>
        </div>
    );
}

function UsageRow({ values, children }: { values: Counts; children: ReactNode }) {
    return (
        <tr>
            <th scope="row" className="px-4 py-3 text-left font-medium">
                {children}
            </th>
            <td className="px-4 py-3 text-right tabular-nums">{count.format(values.article_views)}</td>
            <td className="px-4 py-3 text-right tabular-nums">{count.format(values.full_text_requests)}</td>
        </tr>
    );
}
